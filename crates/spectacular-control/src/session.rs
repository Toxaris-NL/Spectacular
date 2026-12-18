//! In-process session thread that owns and advances a machine.

use spectacular_core::{
    debugger::{
        AccessKind, BreakpointId, BreakpointInfo, DebuggerFrameResult, DebuggerRun,
        DisassemblyLine, StopReason, TraceEntry, MAX_DEBUGGER_BATCH_STEPS,
    },
    formats::{
        self,
        snapshot::{Snapshot, MAX_SNAPSHOT_SIZE},
        FormatError,
    },
    input_queue::InputError,
    keyboard::Key,
    machine::{Machine, RegisterError},
    memory::{MemoryError, ROM_SIZE},
    tape::{LoadMode, TapeError, TapeStatus, Transport},
    ula::Framebuffer,
    z80::Regs,
};
use std::{
    collections::VecDeque,
    error::Error,
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, RwLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const FRAME_PERIOD: Duration = Duration::from_nanos(19_968_000);

enum WorkerCommand {
    RunFrame,
    Resume,
    Pause,
    Key {
        key: Key,
        pressed: bool,
    },
    TypeText(String),
    Debugger {
        command: Command,
        reply: Sender<Result<Reply, CommandError>>,
    },
    Shutdown,
}

/// A 16-bit CPU register that can be changed independently at an instruction boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register16 {
    /// Accumulator and flags.
    Af,
    /// BC register pair.
    Bc,
    /// DE register pair.
    De,
    /// HL register pair.
    Hl,
    /// Alternate AF register pair.
    AfAlt,
    /// Alternate BC register pair.
    BcAlt,
    /// Alternate DE register pair.
    DeAlt,
    /// Alternate HL register pair.
    HlAlt,
    /// IX index register.
    Ix,
    /// IY index register.
    Iy,
    /// Stack pointer.
    Sp,
    /// Program counter.
    Pc,
    /// Internal WZ register.
    Wz,
}

/// An 8-bit CPU register that can be changed independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register8 {
    /// Interrupt vector register.
    I,
    /// Refresh register.
    R,
    /// Internal flags latch.
    Q,
    /// Interrupt mode, limited to 0, 1, or 2.
    InterruptMode,
}

/// A boolean CPU state field that can be changed independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterBool {
    /// First interrupt flip-flop.
    Iff1,
    /// Second interrupt flip-flop.
    Iff2,
    /// HALT state.
    Halted,
    /// Interrupt-related P/V flag latch.
    P,
    /// Interrupt delay after EI.
    EiPending,
}

/// Typed debugger request processed serially by the session worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Replace validated tape media, stopped; do not change CPU execution state.
    InsertTape(formats::tap::Tape),
    /// Play or resume tape without resuming the CPU.
    PlayTape,
    /// Stop tape at its current pulse position.
    StopTape,
    /// Stop and rewind tape.
    RewindTape,
    /// Stop at a zero-based block's pilot start.
    SelectTapeBlock { index: usize },
    /// Change load policy while tape is stopped.
    SetTapeMode(LoadMode),
    /// Inspect coherent tape metadata and progress.
    GetTape,
    /// Captures all portable snapshot fields at one instruction boundary.
    CaptureSnapshot,
    /// Restores portable state atomically and leaves execution paused.
    RestoreSnapshot(Snapshot),
    /// Reads a byte without advancing the machine.
    Peek { address: u16 },
    /// Writes RAM without advancing the machine.
    Poke { address: u16, value: u8 },
    /// Reads a bounded, non-empty memory range without advancing the machine.
    ReadMemoryRange { address: u16, length: usize },
    /// Reads the complete CPU register state.
    GetRegisters,
    /// Replaces the complete CPU register state.
    SetRegisters(Regs),
    /// Updates one register without replacing other state.
    SetRegister16 { register: Register16, value: u16 },
    /// Updates one 8-bit register without replacing other state.
    SetRegister8 { register: Register8, value: u8 },
    /// Updates one boolean CPU state field without replacing other state.
    SetRegisterBool { register: RegisterBool, value: bool },
    /// Adds or updates a PC breakpoint, with an optional condition expression.
    AddPcBreakpoint {
        address: u16,
        condition: Option<String>,
    },
    /// Adds or updates an exact CPU bus watchpoint.
    AddWatchpoint {
        kind: AccessKind,
        address: u16,
        condition: Option<String>,
    },
    /// Removes a breakpoint or watchpoint by ID.
    RemoveBreakpoint { id: BreakpointId },
    /// Lists the machine's installed breakpoints and watchpoints.
    ListBreakpoints,
    /// Executes one instruction unless a PC breakpoint stops first.
    Step,
    /// Starts a resumable CALL/RST/DJNZ-aware step-over operation.
    StepOver,
    /// Starts a resumable run-until operation.
    RunUntil { address: u16 },
    /// Resumes ordinary execution.
    Resume,
    /// Pauses execution at the next instruction boundary.
    Pause,
    /// Enables, resizes, or disables the bounded trace.
    SetTraceCapacity { capacity: Option<usize> },
    /// Retrieves trace entries from oldest to newest.
    TraceEntries,
    /// Disassembles one instruction at an address.
    DisassembleAt { address: u16 },
    /// Disassembles a bounded window around an address.
    DisassembleAround {
        address: u16,
        lines_before: usize,
        lines_after: usize,
    },
}

/// Typed result for a debugger command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Coherent tape metadata/progress without copying raw media.
    Tape(TapeInfo),
    /// Coherent portable register/RAM/ULA state.
    Snapshot(Snapshot),
    /// The command completed without a data result.
    Completed,
    /// A memory byte.
    Byte(u8),
    /// Bytes from a validated memory range, in ascending address order.
    MemoryRange(Vec<u8>),
    /// Complete CPU registers.
    Registers(Regs),
    /// The affected breakpoint identifier.
    BreakpointId(BreakpointId),
    /// Whether a breakpoint or watchpoint was removed.
    BreakpointRemoved(bool),
    /// Installed breakpoints and watchpoints in identifier order.
    Breakpoints(Vec<BreakpointInfo>),
    /// Result of a single debugger step.
    Stepped { stop: Option<StopReason> },
    /// An asynchronous run operation was accepted.
    RunStarted,
    /// Execution paused at an instruction boundary.
    Paused,
    /// Retained instruction trace.
    Trace(Vec<TraceEntry>),
    /// One disassembly row.
    Disassembly(DisassemblyLine),
    /// A disassembly window.
    DisassemblyWindow(Vec<DisassemblyLine>),
}

/// An error returned while processing a typed debugger command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// A tape transport request was rejected.
    Tape(TapeError),
    /// A portable snapshot was invalid.
    Snapshot(FormatError),
    /// The session worker stopped before replying.
    WorkerStopped,
    /// Another resumable debugger target is already active.
    RunAlreadyActive,
    /// A core debugger operation was rejected.
    Debugger(spectacular_core::debugger::DebuggerError),
    /// A debugger write was rejected.
    Memory(MemoryError),
    /// A register update was rejected.
    Registers(RegisterError),
    /// The requested memory range is empty or extends past address 0xFFFF.
    InvalidMemoryRange { address: u16, length: usize },
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tape(error) => write!(formatter, "tape command failed: {error}"),
            Self::Snapshot(error) => write!(formatter, "snapshot restore failed: {error}"),
            Self::WorkerStopped => formatter.write_str("session worker stopped before replying"),
            Self::RunAlreadyActive => {
                formatter.write_str("a debugger run target is already active")
            }
            Self::Debugger(error) => write!(formatter, "debugger command failed: {error}"),
            Self::Memory(error) => write!(formatter, "debugger memory command failed: {error}"),
            Self::Registers(error) => {
                write!(formatter, "debugger register command failed: {error}")
            }
            Self::InvalidMemoryRange { address, length } => write!(
                formatter,
                "memory range {address:04X}..+{length} is empty or exceeds 0xFFFF"
            ),
        }
    }
}

impl Error for CommandError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Tape(error) => Some(error),
            Self::Snapshot(error) => Some(error),
            Self::Debugger(error) => Some(error),
            Self::Memory(error) => Some(error),
            Self::Registers(error) => Some(error),
            Self::WorkerStopped | Self::RunAlreadyActive | Self::InvalidMemoryRange { .. } => None,
        }
    }
}

/// Standard portable snapshot file encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotFormat {
    /// 48K SNA, with PC stored in exported RAM below SP.
    Sna,
    /// Read Z80 v1/v2/v3 and write standard 48K v3.
    Z80,
}

impl SnapshotFormat {
    /// Decode a bounded snapshot image without touching a session.
    pub fn decode(self, bytes: &[u8]) -> Result<Snapshot, FormatError> {
        match self {
            Self::Sna => formats::sna::read(bytes),
            Self::Z80 => formats::z80::read(bytes),
        }
    }

    /// Encode captured portable state without modifying the source machine.
    pub fn encode(self, snapshot: &Snapshot) -> Result<Vec<u8>, FormatError> {
        match self {
            Self::Sna => formats::sna::write(snapshot),
            Self::Z80 => formats::z80::write(snapshot),
        }
    }
}

/// A path-aware failure while reading, decoding or exporting a snapshot.
#[derive(Debug)]
pub enum SnapshotFileError {
    /// Capturing or restoring session state failed.
    Command(CommandError),
    /// File access failed.
    Io { path: PathBuf, source: io::Error },
    /// The file's state cannot be decoded or encoded.
    Format { path: PathBuf, source: FormatError },
    /// The worker replied with an unexpected result.
    UnexpectedReply,
}

impl fmt::Display for SnapshotFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(error) => write!(formatter, "snapshot command failed: {error}"),
            Self::Io { path, source } => {
                write!(formatter, "snapshot file {}: {source}", path.display())
            }
            Self::Format { path, source } => {
                write!(formatter, "snapshot {}: {source}", path.display())
            }
            Self::UnexpectedReply => formatter.write_str("unexpected snapshot command reply"),
        }
    }
}

impl Error for SnapshotFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Command(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::Format { source, .. } => Some(source),
            Self::UnexpectedReply => None,
        }
    }
}

impl From<CommandError> for SnapshotFileError {
    fn from(error: CommandError) -> Self {
        Self::Command(error)
    }
}

/// Read no more than the supported input limit plus one byte, then decode.
pub fn read_snapshot_file(
    path: &Path,
    format: SnapshotFormat,
) -> Result<Snapshot, SnapshotFileError> {
    let bytes = fs::File::open(path)
        .and_then(|file| read_bounded(file, MAX_SNAPSHOT_SIZE))
        .map_err(|source| SnapshotFileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    format
        .decode(&bytes)
        .map_err(|source| SnapshotFileError::Format {
            path: path.to_path_buf(),
            source,
        })
}

fn read_bounded(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Metadata for a raw tape block; binary header names remain lossless.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapeBlockInfo {
    /// Stored flag.
    pub flag: u8,
    /// Bytes including flag and checksum, excluding the TAP length prefix.
    pub raw_length: usize,
    /// Whether the stored block XOR is zero.
    pub checksum_valid: bool,
    /// Recognized conventional header, if present.
    pub header: Option<formats::tap::Header>,
}

/// Tape metadata and position from one worker instruction boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapeInfo {
    /// Current mode, transport and emulated progress.
    pub status: TapeStatus,
    /// Blocks in playback order, without copying their payloads.
    pub blocks: Vec<TapeBlockInfo>,
}

/// Path-aware tape import failure; no previous media is replaced on failure.
#[derive(Debug)]
pub enum TapeFileError {
    /// A session command failed.
    Command(CommandError),
    /// A tape file could not be read.
    Io { path: PathBuf, source: io::Error },
    /// Tape structure or size is unsupported.
    Format { path: PathBuf, source: FormatError },
    /// The worker replied with an unexpected variant.
    UnexpectedReply,
}

impl fmt::Display for TapeFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(error) => write!(formatter, "tape import command failed: {error}"),
            Self::Io { path, source } => {
                write!(formatter, "tape file {}: {source}", path.display())
            }
            Self::Format { path, source } => write!(formatter, "tape {}: {source}", path.display()),
            Self::UnexpectedReply => formatter.write_str("unexpected tape command reply"),
        }
    }
}

impl Error for TapeFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Command(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::Format { source, .. } => Some(source),
            Self::UnexpectedReply => None,
        }
    }
}

/// Read at most 16 MiB plus one overflow byte, then structurally validate TAP.
pub fn read_tape_file(path: &Path) -> Result<formats::tap::Tape, TapeFileError> {
    let bytes = fs::File::open(path)
        .and_then(|file| read_bounded(file, formats::tap::MAX_TAP_SIZE))
        .map_err(|source| TapeFileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    formats::tap::read(&bytes).map_err(|source| TapeFileError::Format {
        path: path.to_path_buf(),
        source,
    })
}

/// Output encoding for a memory dump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryDumpFormat {
    /// Write the selected bytes without a header or transformation.
    Raw,
    /// Write uppercase hexadecimal bytes in 16-byte address-labelled rows.
    Hex,
}

/// An error while exporting a memory range to a file.
#[derive(Debug)]
pub enum MemoryDumpError {
    /// The session could not provide the requested memory range.
    Command(CommandError),
    /// Writing the dump file failed.
    Io { path: PathBuf, source: io::Error },
    /// The command returned an unexpected reply variant.
    UnexpectedReply,
}

impl fmt::Display for MemoryDumpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(error) => write!(formatter, "could not read memory for dump: {error}"),
            Self::Io { path, source } => {
                write!(
                    formatter,
                    "could not write memory dump {}: {source}",
                    path.display()
                )
            }
            Self::UnexpectedReply => {
                formatter.write_str("session returned an unexpected memory dump reply")
            }
        }
    }
}

impl Error for MemoryDumpError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Command(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::UnexpectedReply => None,
        }
    }
}

impl From<CommandError> for MemoryDumpError {
    fn from(error: CommandError) -> Self {
        Self::Command(error)
    }
}

/// The latest published view of a running session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSnapshot {
    /// Coherent tape progress; metadata is available through `Command::GetTape`.
    pub tape: TapeStatus,
    /// Number of frames rendered since session creation or the last snapshot load.
    pub frame_number: u64,
    /// Most recently rendered framebuffer.
    pub framebuffer: Arc<Framebuffer>,
    /// Whether the worker is advancing frames in real time.
    pub running: bool,
    /// Whether the ROM is waiting for keyboard input.
    pub key_request_pending: bool,
    /// Whether text is waiting for a ROM keyboard-input request.
    pub input_waiting: bool,
    /// Most recent scripted-input error, if any.
    pub input_error: Option<InputError>,
    /// Most recent debugger stop, if execution stopped for a debugger reason.
    pub debug_stop: Option<StopReason>,
}

/// An error communicating with or reading state from a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// The session worker has stopped and cannot receive commands.
    WorkerStopped,
    /// The shared session snapshot was poisoned by a panicking thread.
    SnapshotPoisoned,
    /// The session worker panicked before it could shut down.
    WorkerPanicked,
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkerStopped => formatter.write_str("session worker has stopped"),
            Self::SnapshotPoisoned => formatter.write_str("session snapshot lock is poisoned"),
            Self::WorkerPanicked => formatter.write_str("session worker panicked"),
        }
    }
}

impl Error for SessionError {}

/// A client handle for a worker-owned emulation machine.
pub struct Session {
    commands: Sender<WorkerCommand>,
    snapshot: Arc<RwLock<SessionSnapshot>>,
    worker: Option<JoinHandle<Result<(), SessionError>>>,
}

impl Session {
    /// Starts a session worker with the supplied validated 48K ROM.
    pub fn spawn(rom: [u8; ROM_SIZE]) -> io::Result<Self> {
        let machine = Machine::new(rom);
        let snapshot = Arc::new(RwLock::new(SessionSnapshot {
            tape: machine.tape().status(),
            frame_number: 0,
            framebuffer: Arc::new(machine.framebuffer().clone()),
            running: false,
            key_request_pending: false,
            input_waiting: false,
            input_error: None,
            debug_stop: None,
        }));
        let worker_snapshot = Arc::clone(&snapshot);
        let (commands, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("spectacular-session".to_owned())
            .spawn(move || run_worker(machine, receiver, worker_snapshot))?;

        Ok(Self {
            commands,
            snapshot,
            worker: Some(worker),
        })
    }

    /// Requests one emulated frame from the worker.
    pub fn run_frame(&self) -> Result<(), SessionError> {
        self.send(WorkerCommand::RunFrame)
    }

    /// Starts real-time frame execution.
    pub fn resume(&self) -> Result<(), SessionError> {
        self.send(WorkerCommand::Resume)
    }

    /// Pauses real-time frame execution.
    pub fn pause(&self) -> Result<(), SessionError> {
        self.send(WorkerCommand::Pause)
    }

    /// Sets or releases a Spectrum key through the worker.
    pub fn key(&self, key: Key, pressed: bool) -> Result<(), SessionError> {
        self.send(WorkerCommand::Key { key, pressed })
    }

    /// Queues text through the machine's frame-based keyboard input.
    pub fn type_text(&self, text: String) -> Result<(), SessionError> {
        self.send(WorkerCommand::TypeText(text))
    }

    /// Sends a typed debugger request and waits for its result.
    pub fn command(&self, command: Command) -> Result<Reply, CommandError> {
        let (reply_sender, reply_receiver) = mpsc::channel();
        self.commands
            .send(WorkerCommand::Debugger {
                command,
                reply: reply_sender,
            })
            .map_err(|_| CommandError::WorkerStopped)?;
        reply_receiver
            .recv()
            .map_err(|_| CommandError::WorkerStopped)?
    }

    /// Capture once, then encode and write outside the worker/core.
    pub fn save_snapshot(
        &self,
        path: impl AsRef<Path>,
        format: SnapshotFormat,
    ) -> Result<(), SnapshotFileError> {
        let captured = match self.command(Command::CaptureSnapshot)? {
            Reply::Snapshot(snapshot) => snapshot,
            _ => return Err(SnapshotFileError::UnexpectedReply),
        };
        let path = path.as_ref();
        let output = format
            .encode(&captured)
            .map_err(|source| SnapshotFileError::Format {
                path: path.to_path_buf(),
                source,
            })?;
        fs::write(path, output).map_err(|source| SnapshotFileError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Read and validate outside the worker, then restore and publish paused.
    pub fn load_snapshot(
        &self,
        path: impl AsRef<Path>,
        format: SnapshotFormat,
    ) -> Result<(), SnapshotFileError> {
        let snapshot = read_snapshot_file(path.as_ref(), format)?;
        match self.command(Command::RestoreSnapshot(snapshot))? {
            Reply::Completed => Ok(()),
            _ => Err(SnapshotFileError::UnexpectedReply),
        }
    }

    /// Read and validate outside the worker, then insert stopped without resetting the CPU.
    pub fn load_tape(&self, path: impl AsRef<Path>) -> Result<(), TapeFileError> {
        let tape = read_tape_file(path.as_ref())?;
        match self
            .command(Command::InsertTape(tape))
            .map_err(TapeFileError::Command)?
        {
            Reply::Completed => Ok(()),
            _ => Err(TapeFileError::UnexpectedReply),
        }
    }

    /// Writes a validated memory range to a raw binary or address-labelled hex file.
    pub fn dump_memory(
        &self,
        path: impl AsRef<Path>,
        address: u16,
        length: usize,
        format: MemoryDumpFormat,
    ) -> Result<(), MemoryDumpError> {
        let bytes = match self.command(Command::ReadMemoryRange { address, length })? {
            Reply::MemoryRange(bytes) => bytes,
            _ => return Err(MemoryDumpError::UnexpectedReply),
        };
        let output = match format {
            MemoryDumpFormat::Raw => bytes,
            MemoryDumpFormat::Hex => hex_dump(address, &bytes).into_bytes(),
        };
        let path = path.as_ref();
        fs::write(path, output).map_err(|source| MemoryDumpError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Returns a clone of the latest published session state.
    pub fn snapshot(&self) -> Result<SessionSnapshot, SessionError> {
        self.snapshot
            .read()
            .map(|snapshot| snapshot.clone())
            .map_err(|_| SessionError::SnapshotPoisoned)
    }

    /// Stops and joins the session worker.
    pub fn shutdown(mut self) -> Result<(), SessionError> {
        let send_result = self.commands.send(WorkerCommand::Shutdown);
        let join_result = self.join_worker();
        join_result?;
        send_result.map_err(|_| SessionError::WorkerStopped)
    }

    fn send(&self, command: WorkerCommand) -> Result<(), SessionError> {
        self.commands
            .send(command)
            .map_err(|_| SessionError::WorkerStopped)
    }

    fn join_worker(&mut self) -> Result<(), SessionError> {
        if let Some(worker) = self.worker.take() {
            return worker.join().map_err(|_| SessionError::WorkerPanicked)?;
        }
        Ok(())
    }
}

fn uncapped_tape(running: bool, tape: TapeStatus) -> bool {
    running && tape.mode == LoadMode::Accelerated && tape.transport == Transport::Playing
}

fn rebase_tape_deadline(was_uncapped: bool, uncapped: bool, deadline: &mut Instant, now: Instant) {
    if was_uncapped != uncapped {
        *deadline = now;
    }
}

fn run_worker(
    mut machine: Machine,
    commands: mpsc::Receiver<WorkerCommand>,
    snapshot: Arc<RwLock<SessionSnapshot>>,
) -> Result<(), SessionError> {
    let mut frame_number = 0_u64;
    let mut running = false;
    let mut next_frame = Instant::now();
    let mut wait_for_frame_deadline = true;
    let mut active_run: Option<DebuggerRun> = None;
    let mut pending_text = VecDeque::new();
    let mut input_error = None;
    let mut debug_stop = None;

    loop {
        let was_uncapped = uncapped_tape(running, machine.tape().status());
        let command = if running {
            if wait_for_frame_deadline && !was_uncapped {
                let timeout = next_frame.saturating_duration_since(Instant::now());
                match commands.recv_timeout(timeout) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match commands.try_recv() {
                    Ok(command) => Some(command),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };

        let mut reply = None;
        let mut publish_state = true;
        if let Some(command) = command {
            match command {
                WorkerCommand::RunFrame => {
                    machine.run_frame();
                    frame_number += 1;
                    if !pending_text.is_empty() && machine.key_request_pending() {
                        input_error = queue_ready_text(&mut machine, &mut pending_text);
                    }
                    wait_for_frame_deadline = true;
                    next_frame = Instant::now();
                }
                WorkerCommand::Resume => {
                    running = true;
                    active_run = None;
                    debug_stop = None;
                    next_frame = Instant::now();
                    wait_for_frame_deadline = true;
                }
                WorkerCommand::Pause => {
                    running = false;
                    active_run = None;
                    debug_stop = Some(StopReason::Paused {
                        address: machine.regs().pc,
                    });
                }
                WorkerCommand::Key { key, pressed } => machine.key(key, pressed),
                WorkerCommand::TypeText(text) => {
                    if machine.key_request_pending() {
                        input_error = machine.type_text(&text).err();
                    } else {
                        pending_text.push_back(text);
                    }
                }
                WorkerCommand::Debugger {
                    command,
                    reply: sender,
                } => {
                    let was_running = running;
                    let restoring = matches!(&command, Command::RestoreSnapshot(_));
                    let result = handle_debugger_command(
                        &mut machine,
                        command,
                        &mut running,
                        &mut active_run,
                        &mut debug_stop,
                    );
                    if restoring && result.is_ok() {
                        pending_text.clear();
                        input_error = None;
                        frame_number = 0;
                        next_frame = Instant::now();
                        wait_for_frame_deadline = true;
                    }
                    if !was_running && running {
                        next_frame = Instant::now();
                        wait_for_frame_deadline = true;
                    }
                    reply = Some((sender, result));
                }
                WorkerCommand::Shutdown => break,
            }
        } else if running {
            let frame_result = if let Some(run) = &mut active_run {
                machine.run_debugger_frame_batch_until(run, MAX_DEBUGGER_BATCH_STEPS)
            } else {
                machine.run_debugger_frame_batch(MAX_DEBUGGER_BATCH_STEPS)
            };
            match frame_result {
                DebuggerFrameResult::FrameCompleted => {
                    frame_number += 1;
                    if !pending_text.is_empty() && machine.key_request_pending() {
                        input_error = queue_ready_text(&mut machine, &mut pending_text);
                    }
                    wait_for_frame_deadline = true;
                    next_frame += FRAME_PERIOD;
                    let now = Instant::now();
                    if next_frame < now {
                        next_frame = now;
                    }
                }
                DebuggerFrameResult::Stopped(reason) => {
                    running = false;
                    active_run = None;
                    debug_stop = Some(reason);
                }
                DebuggerFrameResult::BatchLimitReached { .. } => {
                    wait_for_frame_deadline = false;
                    publish_state = false;
                }
            }
        }

        let uncapped = uncapped_tape(running, machine.tape().status());
        rebase_tape_deadline(was_uncapped, uncapped, &mut next_frame, Instant::now());
        if was_uncapped || uncapped {
            // M8 will route/mute audio; uncapped M7 must not retain an unused event log.
            machine.take_speaker_events();
        }
        if publish_state {
            publish(
                &machine,
                frame_number,
                running,
                !pending_text.is_empty(),
                input_error,
                debug_stop,
                &snapshot,
            )?;
        }
        if let Some((sender, result)) = reply {
            let _ = sender.send(result);
        }
    }
    Ok(())
}

fn handle_debugger_command(
    machine: &mut Machine,
    command: Command,
    running: &mut bool,
    active_run: &mut Option<DebuggerRun>,
    debug_stop: &mut Option<StopReason>,
) -> Result<Reply, CommandError> {
    match command {
        Command::InsertTape(tape) => {
            machine.tape_mut().insert(tape);
            Ok(Reply::Completed)
        }
        Command::PlayTape => machine
            .tape_mut()
            .play()
            .map(|()| Reply::Completed)
            .map_err(CommandError::Tape),
        Command::StopTape => {
            machine.tape_mut().stop();
            Ok(Reply::Completed)
        }
        Command::RewindTape => {
            machine.tape_mut().rewind();
            Ok(Reply::Completed)
        }
        Command::SelectTapeBlock { index } => machine
            .tape_mut()
            .select_block(index)
            .map(|()| Reply::Completed)
            .map_err(CommandError::Tape),
        Command::SetTapeMode(mode) => machine
            .tape_mut()
            .set_mode(mode)
            .map(|()| Reply::Completed)
            .map_err(CommandError::Tape),
        Command::GetTape => Ok(Reply::Tape(TapeInfo {
            status: machine.tape().status(),
            blocks: machine
                .tape()
                .blocks()
                .iter()
                .map(|block| TapeBlockInfo {
                    flag: block.flag(),
                    raw_length: block.raw().len(),
                    checksum_valid: block.checksum_valid(),
                    header: block.header(),
                })
                .collect(),
        })),
        Command::CaptureSnapshot => Ok(Reply::Snapshot(machine.snapshot())),
        Command::RestoreSnapshot(snapshot) => {
            machine
                .restore_snapshot(&snapshot)
                .map_err(CommandError::Snapshot)?;
            *running = false;
            *active_run = None;
            *debug_stop = None;
            Ok(Reply::Completed)
        }
        Command::Peek { address } => Ok(Reply::Byte(machine.peek(address))),
        Command::Poke { address, value } => machine
            .poke(address, value)
            .map(|()| Reply::Completed)
            .map_err(CommandError::Memory),
        Command::ReadMemoryRange { address, length } => {
            let remaining = (u16::MAX as usize + 1) - usize::from(address);
            if length == 0 || length > remaining {
                return Err(CommandError::InvalidMemoryRange { address, length });
            }
            let mut bytes = Vec::with_capacity(length);
            let mut current = address;
            for _ in 0..length {
                bytes.push(machine.peek(current));
                current = current.wrapping_add(1);
            }
            Ok(Reply::MemoryRange(bytes))
        }
        Command::GetRegisters => Ok(Reply::Registers(machine.regs())),
        Command::SetRegisters(regs) => machine
            .set_regs(&regs)
            .map(|()| Reply::Completed)
            .map_err(CommandError::Registers),
        Command::SetRegister16 { register, value } => {
            let mut regs = machine.regs();
            *match register {
                Register16::Af => &mut regs.af,
                Register16::Bc => &mut regs.bc,
                Register16::De => &mut regs.de,
                Register16::Hl => &mut regs.hl,
                Register16::AfAlt => &mut regs.af_,
                Register16::BcAlt => &mut regs.bc_,
                Register16::DeAlt => &mut regs.de_,
                Register16::HlAlt => &mut regs.hl_,
                Register16::Ix => &mut regs.ix,
                Register16::Iy => &mut regs.iy,
                Register16::Sp => &mut regs.sp,
                Register16::Pc => &mut regs.pc,
                Register16::Wz => &mut regs.wz,
            } = value;
            machine
                .set_regs(&regs)
                .map(|()| Reply::Completed)
                .map_err(CommandError::Registers)
        }
        Command::SetRegister8 { register, value } => {
            let mut regs = machine.regs();
            *match register {
                Register8::I => &mut regs.i,
                Register8::R => &mut regs.r,
                Register8::Q => &mut regs.q,
                Register8::InterruptMode => &mut regs.im,
            } = value;
            machine
                .set_regs(&regs)
                .map(|()| Reply::Completed)
                .map_err(CommandError::Registers)
        }
        Command::SetRegisterBool { register, value } => {
            let mut regs = machine.regs();
            *match register {
                RegisterBool::Iff1 => &mut regs.iff1,
                RegisterBool::Iff2 => &mut regs.iff2,
                RegisterBool::Halted => &mut regs.halted,
                RegisterBool::P => &mut regs.p,
                RegisterBool::EiPending => &mut regs.ei_pending,
            } = value;
            machine
                .set_regs(&regs)
                .map(|()| Reply::Completed)
                .map_err(CommandError::Registers)
        }
        Command::AddPcBreakpoint {
            address,
            condition: Some(condition),
        } => machine
            .add_conditional_pc_breakpoint(address, &condition)
            .map(Reply::BreakpointId)
            .map_err(CommandError::Debugger),
        Command::AddPcBreakpoint {
            address,
            condition: None,
        } => machine
            .add_pc_breakpoint(address)
            .map(Reply::BreakpointId)
            .map_err(CommandError::Debugger),
        Command::AddWatchpoint {
            kind,
            address,
            condition: Some(condition),
        } => machine
            .add_conditional_watchpoint(kind, address, &condition)
            .map(Reply::BreakpointId)
            .map_err(CommandError::Debugger),
        Command::AddWatchpoint {
            kind,
            address,
            condition: None,
        } => machine
            .add_watchpoint(kind, address)
            .map(Reply::BreakpointId)
            .map_err(CommandError::Debugger),
        Command::RemoveBreakpoint { id } => {
            Ok(Reply::BreakpointRemoved(machine.remove_breakpoint(id)))
        }
        Command::ListBreakpoints => Ok(Reply::Breakpoints(machine.breakpoints())),
        Command::Step => {
            *running = false;
            *active_run = None;
            let stop = machine.debugger_step();
            *debug_stop = stop;
            Ok(Reply::Stepped { stop })
        }
        Command::StepOver => {
            if active_run.is_some() {
                return Err(CommandError::RunAlreadyActive);
            }
            *active_run = Some(machine.begin_step_over().map_err(CommandError::Debugger)?);
            *running = true;
            *debug_stop = None;
            Ok(Reply::RunStarted)
        }
        Command::RunUntil { address } => {
            if active_run.is_some() {
                return Err(CommandError::RunAlreadyActive);
            }
            *active_run = Some(machine.begin_run_until(address));
            *running = true;
            *debug_stop = None;
            Ok(Reply::RunStarted)
        }
        Command::Resume => {
            *running = true;
            *active_run = None;
            *debug_stop = None;
            Ok(Reply::RunStarted)
        }
        Command::Pause => {
            *running = false;
            *active_run = None;
            *debug_stop = Some(StopReason::Paused {
                address: machine.regs().pc,
            });
            Ok(Reply::Paused)
        }
        Command::SetTraceCapacity { capacity } => machine
            .set_trace_capacity(capacity)
            .map(|()| Reply::Completed)
            .map_err(CommandError::Debugger),
        Command::TraceEntries => Ok(Reply::Trace(machine.trace_entries())),
        Command::DisassembleAt { address } => machine
            .disassemble_at(address)
            .map(Reply::Disassembly)
            .map_err(CommandError::Debugger),
        Command::DisassembleAround {
            address,
            lines_before,
            lines_after,
        } => machine
            .disassemble_around(address, lines_before, lines_after)
            .map(Reply::DisassemblyWindow)
            .map_err(CommandError::Debugger),
    }
}

fn hex_dump(address: u16, bytes: &[u8]) -> String {
    use fmt::Write as _;

    let mut output = String::with_capacity(bytes.len() * 3 + bytes.len().div_ceil(16) * 6);
    for (row, chunk) in bytes.chunks(16).enumerate() {
        let row_address = usize::from(address) + row * 16;
        write!(&mut output, "{row_address:04X}:").expect("writing to String cannot fail");
        for byte in chunk {
            write!(&mut output, " {byte:02X}").expect("writing to String cannot fail");
        }
        output.push('\n');
    }
    output
}

fn queue_ready_text(
    machine: &mut Machine,
    pending_text: &mut VecDeque<String>,
) -> Option<InputError> {
    let mut first_error = None;
    while let Some(text) = pending_text.pop_front() {
        if let Err(error) = machine.type_text(&text) {
            first_error.get_or_insert(error);
        }
    }
    first_error
}

fn publish(
    machine: &Machine,
    frame_number: u64,
    running: bool,
    input_waiting: bool,
    input_error: Option<InputError>,
    debug_stop: Option<StopReason>,
    snapshot: &RwLock<SessionSnapshot>,
) -> Result<(), SessionError> {
    let mut published = snapshot
        .write()
        .map_err(|_| SessionError::SnapshotPoisoned)?;
    *published = SessionSnapshot {
        tape: machine.tape().status(),
        frame_number,
        framebuffer: Arc::new(machine.framebuffer().clone()),
        running,
        key_request_pending: machine.key_request_pending(),
        input_waiting,
        input_error,
        debug_stop,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn tape_reader_caps_even_an_unending_or_growing_source() {
        let bytes = read_bounded(io::repeat(0), formats::tap::MAX_TAP_SIZE).unwrap();
        assert_eq!(bytes.len(), formats::tap::MAX_TAP_SIZE + 1);
        assert!(matches!(
            formats::tap::read(&bytes),
            Err(FormatError::Unsupported { .. })
        ));
    }

    #[test]
    fn tape_pacing_policy_and_rebasing_cover_stop_end_pause_and_restore() {
        use spectacular_core::tape::{LoadMode, Transport};
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine
            .tape_mut()
            .insert(formats::tap::read(&[2, 0, 0xFF, 0xFF]).unwrap());
        assert!(!uncapped_tape(true, machine.tape().status()));
        machine.tape_mut().play().unwrap();
        assert!(uncapped_tape(true, machine.tape().status()));
        assert!(!uncapped_tape(false, machine.tape().status()));
        let saved = machine.snapshot();
        machine.restore_snapshot(&saved).unwrap();
        assert!(!uncapped_tape(true, machine.tape().status()));
        for mode in [LoadMode::Realtime, LoadMode::Instant] {
            machine.tape_mut().set_mode(mode).unwrap();
            machine.tape_mut().play().unwrap();
            assert!(!uncapped_tape(true, machine.tape().status()));
            machine.tape_mut().stop();
        }
        machine.tape_mut().set_mode(LoadMode::Accelerated).unwrap();
        machine.tape_mut().play().unwrap();
        machine.tape_mut().advance(u64::MAX);
        assert_eq!(machine.tape().status().transport, Transport::EndOfTape);
        assert!(!uncapped_tape(true, machine.tape().status()));
        let now = Instant::now();
        for (before, after) in [(true, false), (false, true), (true, true), (false, false)] {
            let old = now + FRAME_PERIOD * 100;
            let mut deadline = old;
            rebase_tape_deadline(before, after, &mut deadline, now);
            assert_eq!(deadline, if before != after { now } else { old });
        }
    }

    #[test]
    fn tape_commands_preserve_an_active_debugger_target() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        let mut running = true;
        let mut target = Some(machine.begin_run_until(0x9000));
        let before_target = target.clone();
        let mut stop = None;
        for command in [
            Command::InsertTape(formats::tap::read(&[2, 0, 0xFF, 0xFF]).unwrap()),
            Command::PlayTape,
            Command::StopTape,
            Command::RewindTape,
            Command::SelectTapeBlock { index: 0 },
            Command::SetTapeMode(spectacular_core::tape::LoadMode::Realtime),
            Command::GetTape,
        ] {
            handle_debugger_command(&mut machine, command, &mut running, &mut target, &mut stop)
                .unwrap();
            assert!(running);
            assert_eq!(target, before_target);
            assert_eq!(stop, None);
        }
    }

    #[test]
    fn snapshot_capture_is_coherent_while_running() {
        let session = Session::spawn([0; ROM_SIZE]).unwrap();
        let mut state = spectacular_core::formats::snapshot::Snapshot::default();
        state.regs.pc = 0x8000;
        // INC A; LD (0x4000),A; JP 0x8000.
        state.ram[0x4000..0x4007].copy_from_slice(&[0x3C, 0x32, 0, 0x40, 0xC3, 0, 0x80]);
        session.command(Command::RestoreSnapshot(state)).unwrap();
        session.command(Command::Resume).unwrap();
        for _ in 0..32 {
            let Reply::Snapshot(captured) = session.command(Command::CaptureSnapshot).unwrap()
            else {
                panic!("expected portable snapshot");
            };
            let a = captured.regs.af.to_be_bytes()[0];
            let expected = if captured.regs.pc == 0x8001 {
                a.wrapping_sub(1)
            } else {
                a
            };
            assert_eq!(captured.ram[0], expected);
            assert!(session.snapshot().unwrap().running);
        }
        session.shutdown().unwrap();
    }

    #[test]
    fn snapshot_restore_publishes_paused_and_discards_pending_input() {
        let session = Session::spawn([0; ROM_SIZE]).unwrap();
        session.type_text("OLD".into()).unwrap();
        session.key(Key::Space, true).unwrap();
        session
            .command(Command::SetTraceCapacity { capacity: Some(4) })
            .unwrap();
        session.command(Command::Step).unwrap();
        session
            .command(Command::AddPcBreakpoint {
                address: 0x9999,
                condition: None,
            })
            .unwrap();
        let breakpoints = session.command(Command::ListBreakpoints).unwrap();
        session
            .command(Command::RunUntil { address: 0x9998 })
            .unwrap();
        let mut image = spectacular_core::formats::snapshot::Snapshot::default();
        image.regs.pc = 0x8000;
        image.ram[0x1800] = 7;
        image.ram[0] = 0x80;
        image.ram[0x4000..0x4003].copy_from_slice(&[0xC3, 0, 0x80]);
        assert_eq!(
            session.command(Command::RestoreSnapshot(image.clone())),
            Ok(Reply::Completed)
        );
        let published = session.snapshot().unwrap();
        assert!(!published.running);
        assert!(!published.input_waiting);
        assert_eq!(published.input_error, None);
        assert_eq!(published.debug_stop, None);
        assert_eq!(published.frame_number, 0);
        assert_eq!(published.framebuffer.pixel(48, 48), Some([0xD7; 3]));
        assert_eq!(
            session.command(Command::TraceEntries).unwrap(),
            Reply::Trace(vec![])
        );
        assert_eq!(
            session.command(Command::ListBreakpoints).unwrap(),
            breakpoints
        );
        // No old active target survives restoration.
        assert_eq!(session.command(Command::StepOver), Ok(Reply::RunStarted));
        session.command(Command::RestoreSnapshot(image)).unwrap();
        assert!(!session.snapshot().unwrap().running);
        session.shutdown().unwrap();
    }

    #[test]
    fn invalid_snapshot_does_not_cancel_worker_execution_state() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.type_text("A").unwrap();
        let before = machine.clone();
        let mut running = true;
        let mut active = Some(machine.begin_run_until(0x8000));
        let before_active = active.clone();
        let mut stop = Some(StopReason::Paused { address: 0 });
        let mut bad = machine.snapshot();
        bad.regs.im = 3;
        assert!(handle_debugger_command(
            &mut machine,
            Command::RestoreSnapshot(bad),
            &mut running,
            &mut active,
            &mut stop,
        )
        .is_err());
        assert_eq!(machine, before);
        assert!(running);
        assert_eq!(active, before_active);
        assert_eq!(stop, Some(StopReason::Paused { address: 0 }));
    }

    #[test]
    fn snapshot_files_round_trip_and_report_failures_without_mutation() {
        let session = Session::spawn([0; ROM_SIZE]).unwrap();
        let mut image = spectacular_core::formats::snapshot::Snapshot::default();
        image.regs.pc = 0x8000;
        image.regs.sp = 0xFF00;
        image.frame_phase = Some(23456);
        image.ram[0x4000..0x4003].copy_from_slice(&[0xC3, 0, 0x80]);
        session
            .command(Command::RestoreSnapshot(image.clone()))
            .unwrap();
        let before = session.command(Command::CaptureSnapshot).unwrap();
        let path =
            std::env::temp_dir().join(format!("spectacular-snapshot-{}.bin", std::process::id()));
        for format in [SnapshotFormat::Sna, SnapshotFormat::Z80] {
            session.save_snapshot(&path, format).unwrap();
            let decoded = read_snapshot_file(&path, format).unwrap();
            session.load_snapshot(&path, format).unwrap();
            let Reply::Snapshot(captured) = session.command(Command::CaptureSnapshot).unwrap()
            else {
                panic!("expected snapshot");
            };
            let mut expected = decoded;
            expected.frame_phase = Some(expected.frame_phase.unwrap_or(0));
            assert_eq!(captured, expected);
            session
                .command(Command::RestoreSnapshot(image.clone()))
                .unwrap();
        }
        fs::remove_file(&path).unwrap();
        let missing = path.with_extension("missing");
        let error = session
            .load_snapshot(&missing, SnapshotFormat::Z80)
            .unwrap_err();
        assert!(matches!(error, SnapshotFileError::Io { .. }));
        assert!(error.to_string().contains(&missing.display().to_string()));
        assert!(matches!(
            session.save_snapshot(std::env::temp_dir(), SnapshotFormat::Z80),
            Err(SnapshotFileError::Io { .. })
        ));
        fs::write(&path, vec![0; MAX_SNAPSHOT_SIZE + 1]).unwrap();
        assert!(matches!(
            session.load_snapshot(&path, SnapshotFormat::Z80),
            Err(SnapshotFileError::Format { .. })
        ));
        fs::write(&path, [0; 20]).unwrap();
        assert!(session.load_snapshot(&path, SnapshotFormat::Sna).is_err());
        assert_eq!(session.command(Command::CaptureSnapshot).unwrap(), before);
        session
            .command(Command::SetRegister16 {
                register: Register16::Sp,
                value: 0x4000,
            })
            .unwrap();
        let before = session.command(Command::CaptureSnapshot).unwrap();
        assert!(matches!(
            session.save_snapshot(&path, SnapshotFormat::Sna),
            Err(SnapshotFileError::Format { .. })
        ));
        assert_eq!(session.command(Command::CaptureSnapshot).unwrap(), before);
        fs::remove_file(path).unwrap();
        session.shutdown().unwrap();
    }

    fn wait_for(
        session: &Session,
        predicate: impl Fn(&SessionSnapshot) -> bool,
    ) -> SessionSnapshot {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let snapshot = session.snapshot().expect("read session snapshot");
            if predicate(&snapshot) {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "session worker did not publish state"
            );
            thread::yield_now();
        }
    }

    #[test]
    fn worker_publishes_frames_and_shuts_down() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");

        session.run_frame().expect("request frame");
        let snapshot = wait_for(&session, |state| state.frame_number == 1);
        assert_eq!(snapshot.framebuffer.width(), 352);
        assert_eq!(snapshot.framebuffer.height(), 296);

        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn realtime_frames_are_paced_and_pause_stops_advancement() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let started = Instant::now();

        session.resume().expect("start emulation");
        wait_for(&session, |state| state.frame_number >= 3);
        assert!(started.elapsed() >= FRAME_PERIOD);

        session.pause().expect("pause emulation");
        let paused = wait_for(&session, |state| !state.running);
        thread::sleep(FRAME_PERIOD * 2);
        assert_eq!(
            session.snapshot().expect("read paused state").frame_number,
            paused.frame_number
        );

        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn scripted_text_waits_for_rom_keyboard_readiness() {
        let mut rom = [0; ROM_SIZE];
        rom[..3].copy_from_slice(&[0xC3, 0xA8, 0x10]);
        let session = Session::spawn(rom).expect("start session");

        session
            .type_text("A".to_owned())
            .expect("send scripted input");
        let waiting = wait_for(&session, |state| state.input_waiting);
        assert!(!waiting.key_request_pending);

        session.resume().expect("start emulation");
        let ready = wait_for(&session, |state| {
            state.frame_number > 0 && state.key_request_pending && !state.input_waiting
        });
        assert!(ready.key_request_pending);

        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn invalid_scripted_text_is_reported_at_keyboard_readiness() {
        let mut rom = [0; ROM_SIZE];
        rom[..3].copy_from_slice(&[0xC3, 0xA8, 0x10]);
        let session = Session::spawn(rom).expect("start session");

        session
            .type_text("A€".to_owned())
            .expect("send scripted input");
        session.resume().expect("start emulation");
        let snapshot = wait_for(&session, |state| state.input_error.is_some());
        assert_eq!(
            snapshot.input_error,
            Some(InputError::UnsupportedCharacter('€'))
        );
        assert!(!snapshot.input_waiting);

        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn typed_commands_break_step_edit_and_resume_at_instruction_boundaries() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                sp: 0x8000,
                ..Regs::default()
            }))
            .expect("set initial registers");
        for (address, value) in [
            (0x4000, 0x00),
            (0x4001, 0x3A),
            (0x4002, 0x00),
            (0x4003, 0x50),
            (0x4004, 0x32),
            (0x4005, 0x01),
            (0x4006, 0x50),
            (0x4007, 0x76),
            (0x5000, 0x01),
        ] {
            session
                .command(Command::Poke { address, value })
                .expect("write test program");
        }
        let first = match session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: None,
            })
            .expect("add initial breakpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected breakpoint reply: {reply:?}"),
        };
        let final_breakpoint = match session
            .command(Command::AddPcBreakpoint {
                address: 0x4007,
                condition: None,
            })
            .expect("add final breakpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected breakpoint reply: {reply:?}"),
        };

        assert_eq!(session.command(Command::Resume), Ok(Reply::RunStarted));
        let stopped = wait_for(&session, |state| {
            matches!(
                state.debug_stop,
                Some(StopReason::ProgramCounterBreakpoint {
                    address: 0x4000,
                    ..
                })
            )
        });
        assert!(!stopped.running);
        assert_eq!(
            session.command(Command::Step),
            Ok(Reply::Stepped { stop: None })
        );
        assert_eq!(
            session.command(Command::Poke {
                address: 0x5000,
                value: 0x02,
            }),
            Ok(Reply::Completed)
        );
        assert_eq!(session.command(Command::Resume), Ok(Reply::RunStarted));

        let stopped = wait_for(&session, |state| {
            matches!(
                state.debug_stop,
                Some(StopReason::ProgramCounterBreakpoint {
                    address: 0x4007,
                    ..
                })
            )
        });
        assert!(!stopped.running);
        assert_eq!(
            session.command(Command::Peek { address: 0x5001 }),
            Ok(Reply::Byte(0x02))
        );
        assert!(matches!(
            stopped.debug_stop,
            Some(StopReason::ProgramCounterBreakpoint {
                breakpoint_id,
                address: 0x4007,
            }) if breakpoint_id == final_breakpoint
        ));
        assert!(session
            .command(Command::RemoveBreakpoint { id: first })
            .is_ok());
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn typed_commands_edit_screen_while_running_after_break_and_step() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x8000,
                ..Regs::default()
            }))
            .expect("set PC");
        for (address, value) in [
            (0x8000, 0x00),
            (0x8001, 0xC3),
            (0x8002, 0x01),
            (0x8003, 0x80),
            (0x4000, 0x00),
            (0x5800, 0x07),
        ] {
            session
                .command(Command::Poke { address, value })
                .expect("initialize program and screen");
        }
        let breakpoint = match session
            .command(Command::AddPcBreakpoint {
                address: 0x8000,
                condition: None,
            })
            .expect("set breakpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected breakpoint reply: {reply:?}"),
        };
        assert_eq!(session.command(Command::Resume), Ok(Reply::RunStarted));
        wait_for(&session, |state| {
            matches!(
                state.debug_stop,
                Some(StopReason::ProgramCounterBreakpoint {
                    address: 0x8000,
                    ..
                })
            )
        });
        assert_eq!(
            session.command(Command::Step),
            Ok(Reply::Stepped { stop: None })
        );
        assert_eq!(
            session.command(Command::RemoveBreakpoint { id: breakpoint }),
            Ok(Reply::BreakpointRemoved(true))
        );
        assert_eq!(session.command(Command::Resume), Ok(Reply::RunStarted));
        let before = wait_for(&session, |state| state.running && state.frame_number >= 2);
        assert_eq!(before.framebuffer.pixel(48, 48), Some([0, 0, 0]));
        assert_eq!(
            session.command(Command::Poke {
                address: 0x4000,
                value: 0xFF
            }),
            Ok(Reply::Completed)
        );
        let after = wait_for(&session, |state| {
            state.running && state.frame_number >= before.frame_number + 2
        });
        assert_ne!(
            after.framebuffer.pixel(48, 48),
            before.framebuffer.pixel(48, 48)
        );
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn pause_interrupts_run_until_and_publishes_the_stop_reason() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                ..Regs::default()
            }))
            .expect("set initial PC");
        session
            .command(Command::Poke {
                address: 0x4000,
                value: 0x18,
            })
            .expect("write infinite loop");
        session
            .command(Command::Poke {
                address: 0x4001,
                value: 0xFE,
            })
            .expect("write loop displacement");
        assert_eq!(
            session.command(Command::RunUntil { address: 0x5000 }),
            Ok(Reply::RunStarted)
        );
        wait_for(&session, |state| state.running);
        assert_eq!(session.command(Command::Pause), Ok(Reply::Paused));
        let paused = wait_for(&session, |state| !state.running);
        assert!(matches!(
            paused.debug_stop,
            Some(StopReason::Paused { address: 0x4000 })
        ));
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn typed_commands_propagate_validation_and_rom_write_errors() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        assert_eq!(
            session.command(Command::Poke {
                address: 0x0000,
                value: 0xFF,
            }),
            Err(CommandError::Memory(MemoryError::WriteToRom {
                address: 0x0000,
            }))
        );
        assert_eq!(
            session.command(Command::SetRegisters(Regs {
                im: 3,
                ..Regs::default()
            })),
            Err(CommandError::Registers(
                RegisterError::InvalidInterruptMode(3)
            ))
        );
        assert!(matches!(
            session.command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: Some("A ==".to_owned()),
            }),
            Err(CommandError::Debugger(
                spectacular_core::debugger::DebuggerError::InvalidCondition(_)
            ))
        ));
        assert_eq!(
            session.command(Command::Peek { address: 0x4000 }),
            Ok(Reply::Byte(0))
        );
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn memory_dumps_write_raw_bytes_and_addressed_hex_rows() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let expected = (0..=16).collect::<Vec<u8>>();
        for (offset, value) in expected.iter().copied().enumerate() {
            session
                .command(Command::Poke {
                    address: 0x4000 + offset as u16,
                    value,
                })
                .expect("write test memory");
        }

        let raw_path = std::env::temp_dir().join(format!(
            "spectacular-memory-dump-raw-{}.bin",
            std::process::id()
        ));
        session
            .dump_memory(&raw_path, 0x4000, expected.len(), MemoryDumpFormat::Raw)
            .expect("write raw memory dump");
        assert_eq!(fs::read(&raw_path).expect("read raw dump"), expected);
        fs::remove_file(&raw_path).expect("remove raw dump");

        let hex_path = std::env::temp_dir().join(format!(
            "spectacular-memory-dump-hex-{}.txt",
            std::process::id()
        ));
        session
            .dump_memory(&hex_path, 0x4000, expected.len(), MemoryDumpFormat::Hex)
            .expect("write hexadecimal memory dump");
        assert_eq!(
            fs::read_to_string(&hex_path).expect("read hex dump"),
            "4000: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F\n4010: 10\n"
        );
        fs::remove_file(&hex_path).expect("remove hex dump");
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn memory_dump_rejects_invalid_ranges_and_reports_file_errors() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        for (address, length) in [(0x4000, 0), (0xFFFF, 2)] {
            assert_eq!(
                session.command(Command::ReadMemoryRange { address, length }),
                Err(CommandError::InvalidMemoryRange { address, length })
            );
        }
        assert_eq!(
            session.command(Command::ReadMemoryRange {
                address: 0xFFFF,
                length: 1,
            }),
            Ok(Reply::MemoryRange(vec![0]))
        );

        let missing_directory = std::env::temp_dir().join(format!(
            "spectacular-memory-dump-missing-{}",
            std::process::id()
        ));
        let error = session
            .dump_memory(
                missing_directory.join("dump.bin"),
                0x4000,
                1,
                MemoryDumpFormat::Raw,
            )
            .expect_err("missing parent directory should fail");
        assert!(matches!(
            error,
            MemoryDumpError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound
        ));
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn typed_commands_expose_conditions_trace_and_disassembly() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                ..Regs::default()
            }))
            .expect("set initial PC");
        session
            .command(Command::Poke {
                address: 0x4000,
                value: 0x00,
            })
            .expect("write NOP");
        session
            .command(Command::SetTraceCapacity { capacity: Some(4) })
            .expect("enable trace");
        let pc_breakpoint = match session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: Some("A == 1".to_owned()),
            })
            .expect("add conditional PC breakpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected breakpoint reply: {reply:?}"),
        };
        let read_watchpoint = match session
            .command(Command::AddWatchpoint {
                kind: AccessKind::MemoryRead,
                address: 0x4000,
                condition: Some("A == 0".to_owned()),
            })
            .expect("add conditional read watchpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected watchpoint reply: {reply:?}"),
        };

        assert!(matches!(
            session.command(Command::Step),
            Ok(Reply::Stepped {
                stop: Some(StopReason::Watchpoint {
                    address: 0x4000,
                    ..
                })
            })
        ));
        let trace = match session.command(Command::TraceEntries).expect("get trace") {
            Reply::Trace(entries) => entries,
            reply => panic!("unexpected trace reply: {reply:?}"),
        };
        assert_eq!(trace.len(), 1);
        assert_eq!(trace[0].address, 0x4000);
        assert_eq!(trace[0].bytes, [0x00]);
        let line = match session
            .command(Command::DisassembleAt { address: 0x4001 })
            .expect("disassemble next instruction")
        {
            Reply::Disassembly(line) => line,
            reply => panic!("unexpected disassembly reply: {reply:?}"),
        };
        assert_eq!(line.text, "NOP");
        assert!(line.is_pc);
        assert!(matches!(
            session.command(Command::DisassembleAround {
                address: 0x4001,
                lines_before: 1,
                lines_after: 1,
            }),
            Ok(Reply::DisassemblyWindow(lines)) if lines.len() == 3
        ));
        assert!(matches!(
            session.command(Command::DisassembleAround {
                address: 0x4001,
                lines_before: 100,
                lines_after: 0,
            }),
            Err(CommandError::Debugger(
                spectacular_core::debugger::DebuggerError::TooManyDisassemblyLines(101)
            ))
        ));
        assert_eq!(
            session.command(Command::RemoveBreakpoint { id: pc_breakpoint }),
            Ok(Reply::BreakpointRemoved(true))
        );
        assert_eq!(
            session.command(Command::RemoveBreakpoint {
                id: read_watchpoint
            }),
            Ok(Reply::BreakpointRemoved(true))
        );
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn breakpoint_list_reflects_installed_conditions_updates_and_removal() {
        use spectacular_core::debugger::{BreakpointInfo, BreakpointKind};

        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let pc = match session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: Some("A == 1".into()),
            })
            .expect("install PC breakpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected reply: {reply:?}"),
        };
        let watch = match session
            .command(Command::AddWatchpoint {
                kind: AccessKind::PortOutput,
                address: 0x00FE,
                condition: None,
            })
            .expect("install watchpoint")
        {
            Reply::BreakpointId(id) => id,
            reply => panic!("unexpected reply: {reply:?}"),
        };
        assert_eq!(
            session.command(Command::ListBreakpoints),
            Ok(Reply::Breakpoints(vec![
                BreakpointInfo {
                    id: pc,
                    kind: BreakpointKind::ProgramCounter,
                    address: 0x4000,
                    condition: Some("A == 1".into()),
                },
                BreakpointInfo {
                    id: watch,
                    kind: BreakpointKind::Watchpoint(AccessKind::PortOutput),
                    address: 0x00FE,
                    condition: None,
                }
            ]))
        );
        session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: None,
            })
            .expect("duplicate preserves condition");
        assert!(session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: Some("invalid".into()),
            })
            .is_err());
        match session.command(Command::ListBreakpoints) {
            Ok(Reply::Breakpoints(entries)) => {
                assert_eq!(entries[0].condition.as_deref(), Some("A == 1"));
            }
            reply => panic!("unexpected reply: {reply:?}"),
        }
        session
            .command(Command::AddPcBreakpoint {
                address: 0x4000,
                condition: Some("A == 2".into()),
            })
            .expect("update condition");
        session
            .command(Command::RemoveBreakpoint { id: watch })
            .expect("remove watchpoint");
        assert_eq!(
            session.command(Command::ListBreakpoints),
            Ok(Reply::Breakpoints(vec![BreakpointInfo {
                id: pc,
                kind: BreakpointKind::ProgramCounter,
                address: 0x4000,
                condition: Some("A == 2".into()),
            }]))
        );
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn typed_step_over_runs_asynchronously_to_its_target() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                sp: 0x8000,
                ..Regs::default()
            }))
            .expect("set initial registers");
        for (address, value) in [
            (0x4000, 0xCD),
            (0x4001, 0x00),
            (0x4002, 0x41),
            (0x4100, 0xC9),
        ] {
            session
                .command(Command::Poke { address, value })
                .expect("write call program");
        }

        assert_eq!(session.command(Command::StepOver), Ok(Reply::RunStarted));
        let stopped = wait_for(&session, |state| {
            matches!(
                state.debug_stop,
                Some(StopReason::StepOverComplete { address: 0x4003 })
            )
        });
        assert!(!stopped.running);
        let regs = match session
            .command(Command::GetRegisters)
            .expect("read registers at step-over target")
        {
            Reply::Registers(regs) => regs,
            reply => panic!("unexpected register reply: {reply:?}"),
        };
        assert_eq!(regs.pc, 0x4003);
        assert_eq!(regs.sp, 0x8000);
        session.shutdown().expect("stop session worker");
    }

    #[test]
    fn concurrent_typed_requests_are_serialized_by_the_worker() {
        let session = Arc::new(Session::spawn([0; ROM_SIZE]).expect("start session"));
        let mut clients = Vec::new();
        for address in 0x5000..0x5008 {
            let client = Arc::clone(&session);
            clients.push(thread::spawn(move || {
                client
                    .command(Command::Poke {
                        address,
                        value: address as u8,
                    })
                    .expect("write through worker");
                client
                    .command(Command::Peek { address })
                    .expect("read through worker")
            }));
        }
        for (offset, client) in clients.into_iter().enumerate() {
            assert_eq!(
                client.join().expect("join command client"),
                Reply::Byte((0x5000 + offset) as u8)
            );
        }
        let session = match Arc::try_unwrap(session) {
            Ok(session) => session,
            Err(_) => panic!("all command clients should have released the session"),
        };
        session.shutdown().expect("stop session worker");
    }
}
