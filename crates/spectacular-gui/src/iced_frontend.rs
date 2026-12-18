use crate::{
    file_import::{load_file, ImportedFile},
    presentation::render_framebuffer,
};
use iced::{
    event::{self, Event},
    keyboard::{key, Event as KeyboardEvent, Key},
    widget::{
        button, column, container, image, operation, progress_bar, row, scrollable, text,
        text_input,
    },
    window, ContentFit, Element, Fill, FillPortion, Subscription, Task,
};
use rfd::FileDialog;
use spectacular_control::{
    config::{AppConfig, HostKey},
    host_keyboard::{HostKeyMapper, KeyChange},
    rom::load_48k_rom,
    session::{
        Command, MemoryDumpFormat, Register16, Register8, RegisterBool, Reply, Session,
        SessionError, SessionSnapshot, SnapshotFormat, TapeBlockInfo,
    },
};
use spectacular_core::{
    debugger::{
        AccessKind, BreakpointId, BreakpointInfo, BreakpointKind, DisassemblyLine, TraceEntry,
    },
    input_queue::InputError,
    tape::{LoadMode, Transport},
    ula::{BorderSize, Framebuffer},
    z80::Regs,
};
use std::{error::Error, io, path::Path, sync::Mutex};

const EDITOR_IDS: [&str; 7] = [
    "register-name",
    "register-value",
    "breakpoint-address",
    "breakpoint-condition",
    "memory-address",
    "memory-value",
    "dump-length",
];

pub fn run() -> Result<(), Box<dyn Error>> {
    let config_path = AppConfig::find_config_file()?;
    let config = if let Some(path) = config_path.as_deref() {
        AppConfig::load(path)?
    } else {
        AppConfig::default()
    };
    let rom = load_48k_rom(config_path.as_deref(), None)?;
    let session = Session::spawn(rom)?;
    session.command(Command::Resume)?;
    let app = SpectacularApp::new(session, HostKeyMapper::new(config.keyboard))?;
    let initial_state = Mutex::new(Some(app));

    iced::application(
        move || {
            initial_state
                .lock()
                .expect("application state lock is not poisoned")
                .take()
                .expect("Iced initializes the application state once")
        },
        update,
        view,
    )
    .window_size((900, 680))
    .subscription(subscription)
    .run()?;
    Ok(())
}

#[derive(Debug, Clone)]
enum Message {
    TapeCommand(Command),
    Refresh,
    WindowOpened(window::Id),
    UiEvent(Event),
    KeyboardFocusResult { event: Event, focused: bool },
    Step,
    Resume,
    Pause,
    ToggleAspect,
    ToggleBorder,
    ToggleFullscreen,
    OpenListing,
    SaveSnapshot(SnapshotFormat),
    ReleaseKeys,
    BreakpointAddress(String),
    BreakpointCondition(String),
    CycleBreakpointKind,
    AddBreakpoint,
    RemoveBreakpoint(BreakpointId),
    MemoryAddress(String),
    MemoryValue(String),
    ReadMemory,
    WriteMemory,
    StepOver,
    RunUntil,
    RegisterName(String),
    RegisterValue(String),
    WriteRegister,
    EnableTrace,
    DisableTrace,
    DumpLength(String),
    Dump(MemoryDumpFormat),
}

struct SpectacularApp {
    tape_blocks: Vec<TapeBlockInfo>,
    session: Option<Session>,
    mapper: HostKeyMapper,
    snapshot: SessionSnapshot,
    registers: Regs,
    disassembly: Vec<DisassemblyLine>,
    breakpoints: Vec<BreakpointInfo>,
    breakpoint_address: String,
    breakpoint_condition: String,
    breakpoint_kind: BreakpointKind,
    memory_address: String,
    memory_value: String,
    memory_base: u16,
    memory: Vec<u8>,
    register_name: String,
    register_value: String,
    trace_enabled: bool,
    trace: Vec<TraceEntry>,
    dump_length: String,
    image: image::Handle,
    preserve_aspect: bool,
    show_border: bool,
    fullscreen: bool,
    window_id: Option<window::Id>,
    reported_input_error: Option<InputError>,
    snapshot_status: Option<String>,
    error: Option<String>,
}

impl SpectacularApp {
    fn new(session: Session, mapper: HostKeyMapper) -> Result<Self, Box<dyn Error>> {
        let snapshot = session.snapshot()?;
        let registers = read_registers(&session)?;
        let image = framebuffer_image(&snapshot.framebuffer, true)?;
        let mut app = Self {
            tape_blocks: Vec::new(),
            session: Some(session),
            mapper,
            snapshot,
            registers,
            disassembly: Vec::new(),
            breakpoints: Vec::new(),
            breakpoint_address: String::new(),
            breakpoint_condition: String::new(),
            breakpoint_kind: BreakpointKind::ProgramCounter,
            memory_address: "4000".into(),
            memory_value: String::new(),
            memory_base: 0x4000,
            memory: Vec::new(),
            register_name: "AF".into(),
            register_value: String::new(),
            trace_enabled: false,
            trace: Vec::new(),
            dump_length: "100".into(),
            image,
            preserve_aspect: true,
            show_border: true,
            fullscreen: false,
            window_id: None,
            reported_input_error: None,
            snapshot_status: None,
            error: None,
        };
        app.refresh_disassembly();
        app.refresh_breakpoints();
        app.read_memory();
        app.refresh_tape();
        Ok(app)
    }

    fn refresh_tape(&mut self) {
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.command(Command::GetTape) {
            Ok(Reply::Tape(info)) => {
                self.snapshot.tape = info.status;
                self.tape_blocks = info.blocks;
            }
            Ok(reply) => self.report_error(format!("unexpected tape metadata reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn tape_command(&mut self, command: Command) {
        let result = self
            .session
            .as_ref()
            .ok_or(spectacular_control::session::CommandError::WorkerStopped)
            .and_then(|session| session.command(command));
        match result {
            Ok(Reply::Completed) => {
                self.error = None;
                self.refresh();
                self.refresh_tape();
            }
            Ok(reply) => self.report_error(format!("unexpected tape command reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn refresh(&mut self) {
        let snapshot_result = match self.session.as_ref() {
            Some(session) => session.snapshot(),
            None => return,
        };
        match snapshot_result {
            Ok(snapshot) => {
                if snapshot.framebuffer != self.snapshot.framebuffer {
                    match framebuffer_image(&snapshot.framebuffer, self.show_border) {
                        Ok(image) => self.image = image,
                        Err(error) => self.report_error(error),
                    }
                }
                if snapshot.frame_number != self.snapshot.frame_number
                    || snapshot.running != self.snapshot.running
                    || snapshot.debug_stop != self.snapshot.debug_stop
                {
                    self.refresh_registers();
                }
                self.update_input_error(snapshot.input_error);
                self.snapshot = snapshot;
                self.refresh_breakpoints();
                self.refresh_memory();
                if self.trace_enabled {
                    self.refresh_trace();
                }
            }
            Err(error) => self.report_error(error),
        }
    }

    fn handle_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Window(window::Event::FileDropped(path)) => {
                self.open_path(Some(&path));
                Task::none()
            }
            Event::Window(window::Event::Unfocused) => {
                self.release_keys();
                Task::none()
            }
            Event::Keyboard(KeyboardEvent::KeyPressed {
                modified_key,
                physical_key,
                modifiers,
                repeat,
                ..
            }) => {
                if repeat {
                    return Task::none();
                }
                let physical = host_key_from_physical(physical_key);
                if let Some(key::Code::F2) = physical_key_code(physical_key) {
                    self.preserve_aspect = !self.preserve_aspect;
                    return Task::none();
                }
                if let Some(key::Code::F3) = physical_key_code(physical_key) {
                    self.show_border = !self.show_border;
                    self.refresh_image();
                    return Task::none();
                }
                if let Some(key::Code::F11) = physical_key_code(physical_key) {
                    return self.toggle_fullscreen();
                }
                if modifiers.control() && physical_key_code(physical_key) == Some(key::Code::KeyO) {
                    self.open_listing();
                    return Task::none();
                }

                let logical = host_key_from_logical(&modified_key);
                if let Some(identity) = physical.or(logical) {
                    let changes = self.mapper.key_down_with_identity(
                        identity,
                        logical.unwrap_or(identity),
                        physical,
                    );
                    self.send_key_changes(changes);
                }
                Task::none()
            }
            Event::Keyboard(KeyboardEvent::KeyReleased {
                key, physical_key, ..
            }) => {
                let identity =
                    host_key_from_physical(physical_key).or_else(|| host_key_from_logical(&key));
                if let Some(identity) = identity {
                    let changes = self.mapper.key_up_with_identity(identity);
                    self.send_key_changes(changes);
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn handle_command(&mut self, command: Command) {
        let result = self
            .session
            .as_ref()
            .ok_or(spectacular_control::session::CommandError::WorkerStopped)
            .and_then(|session| session.command(command));
        match result {
            Ok(Reply::Registers(registers)) => self.registers = registers,
            Ok(Reply::Stepped { .. }) => {
                self.refresh();
                self.refresh_registers();
            }
            Ok(Reply::RunStarted | Reply::Paused) => self.refresh(),
            Ok(reply) => self.report_error(format!("unexpected debugger reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn refresh_registers(&mut self) {
        let result = self.session.as_ref().map(read_registers);
        match result {
            Some(Ok(registers)) => {
                self.registers = registers;
                self.refresh_disassembly();
            }
            Some(Err(error)) => self.report_error(error),
            None => {}
        }
    }

    fn refresh_disassembly(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let result = session.command(Command::DisassembleAround {
            address: self.registers.pc,
            lines_before: 2,
            lines_after: 5,
        });
        match result {
            Ok(Reply::DisassemblyWindow(lines)) => self.disassembly = lines,
            Ok(reply) => {
                self.disassembly.clear();
                self.report_error(format!("unexpected disassembly reply: {reply:?}"));
            }

            Err(error) => {
                self.disassembly.clear();
                self.report_error(error);
            }
        }
    }

    fn refresh_breakpoints(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        match session.command(Command::ListBreakpoints) {
            Ok(Reply::Breakpoints(entries)) => self.breakpoints = entries,
            Ok(reply) => self.report_error(format!("unexpected breakpoint list reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn add_breakpoint(&mut self) {
        let address = self.breakpoint_address.trim().trim_start_matches("0x");
        let address = match u16::from_str_radix(address, 16) {
            Ok(address) => address,
            Err(_) => {
                self.report_error(
                    "Breakpoint address must be a hexadecimal value from 0000 to FFFF",
                );
                return;
            }
        };
        let condition = if self.breakpoint_condition.trim().is_empty() {
            None
        } else {
            Some(self.breakpoint_condition.clone())
        };
        let command = match self.breakpoint_kind {
            BreakpointKind::ProgramCounter => Command::AddPcBreakpoint { address, condition },
            BreakpointKind::Watchpoint(kind) => Command::AddWatchpoint {
                kind,
                address,
                condition,
            },
        };
        self.change_breakpoint(command);
    }

    fn change_breakpoint(&mut self, command: Command) {
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.command(command) {
            Ok(Reply::BreakpointId(_) | Reply::BreakpointRemoved(true)) => {
                self.error = None;
                self.refresh_breakpoints();
            }

            Ok(Reply::BreakpointRemoved(false)) => {
                self.report_error("breakpoint no longer exists");
                self.refresh_breakpoints();
            }
            Ok(reply) => self.report_error(format!("unexpected breakpoint reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn read_memory(&mut self) {
        match parse_hex_u16(&self.memory_address) {
            Some(address) => {
                self.memory_base = address;
                self.refresh_memory();
            }
            None => self.report_error("Memory address must be hexadecimal from 0000 to FFFF"),
        }
    }

    fn refresh_memory(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let length = (0x10000usize - usize::from(self.memory_base)).min(16);
        match session.command(Command::ReadMemoryRange {
            address: self.memory_base,
            length,
        }) {
            Ok(Reply::MemoryRange(bytes)) => self.memory = bytes,
            Ok(reply) => self.report_error(format!("unexpected memory reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn write_memory(&mut self) {
        let (Some(address), Some(value)) = (
            parse_hex_u16(&self.memory_address),
            parse_hex_u16(&self.memory_value).and_then(|value| u8::try_from(value).ok()),
        ) else {
            self.report_error("Enter a hexadecimal address and byte value");
            return;
        };
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.command(Command::Poke { address, value }) {
            Ok(Reply::Completed) => {
                self.error = None;
                self.memory_base = address;
                self.refresh_memory();
            }
            Ok(reply) => self.report_error(format!("unexpected memory write reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn write_register(&mut self) {
        let Some(value) = parse_hex_u16(&self.register_value) else {
            self.report_error("Register value must be hexadecimal from 0000 to FFFF");
            return;
        };
        let name = self.register_name.trim().to_ascii_uppercase();
        let byte_register = match name.as_str() {
            "I" => Some(Register8::I),
            "R" => Some(Register8::R),
            "Q" => Some(Register8::Q),
            "IM" => Some(Register8::InterruptMode),
            _ => None,
        };
        let bool_register = match name.as_str() {
            "IFF1" => Some(RegisterBool::Iff1),
            "IFF2" => Some(RegisterBool::Iff2),
            "HALT" => Some(RegisterBool::Halted),
            "P" => Some(RegisterBool::P),
            "EI_PENDING" => Some(RegisterBool::EiPending),
            _ => None,
        };
        let command = if let Some(register) = byte_register {
            let Ok(value) = u8::try_from(value) else {
                self.report_error("8-bit register value must be between 00 and FF");
                return;
            };
            Command::SetRegister8 { register, value }
        } else if let Some(register) = bool_register {
            let value = match value {
                0 => false,
                1 => true,
                _ => {
                    self.report_error("Boolean register value must be 0 or 1");
                    return;
                }
            };
            Command::SetRegisterBool { register, value }
        } else {
            let register = match name.as_str() {
                "AF" => Register16::Af,
                "BC" => Register16::Bc,
                "DE" => Register16::De,
                "HL" => Register16::Hl,
                "AF'" => Register16::AfAlt,
                "BC'" => Register16::BcAlt,
                "DE'" => Register16::DeAlt,
                "HL'" => Register16::HlAlt,
                "IX" => Register16::Ix,
                "IY" => Register16::Iy,
                "SP" => Register16::Sp,
                "PC" => Register16::Pc,
                "WZ" => Register16::Wz,
                _ => {
                    self.report_error(format!("Unknown register: {name}"));
                    return;
                }
            };
            Command::SetRegister16 { register, value }
        };
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.command(command) {
            Ok(Reply::Completed) => {
                self.error = None;
                self.refresh_registers();
            }
            Ok(reply) => self.report_error(format!("unexpected register write reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn set_trace(&mut self, enabled: bool) {
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.command(Command::SetTraceCapacity {
            capacity: enabled.then_some(256),
        }) {
            Ok(Reply::Completed) => {
                self.trace_enabled = enabled;
                self.error = None;
                self.refresh_trace();
            }
            Ok(reply) => self.report_error(format!("unexpected trace reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn refresh_trace(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        match session.command(Command::TraceEntries) {
            Ok(Reply::Trace(entries)) => self.trace = entries,
            Ok(reply) => self.report_error(format!("unexpected trace reply: {reply:?}")),
            Err(error) => self.report_error(error),
        }
    }

    fn dump_memory(&mut self, format: MemoryDumpFormat) {
        let Some(path) = FileDialog::new().set_title("Save memory dump").save_file() else {
            return;
        };
        self.dump_to_path(&path, format);
    }

    fn dump_to_path(&mut self, path: &Path, format: MemoryDumpFormat) {
        let (Some(address), Some(length)) = (
            parse_hex_u16(&self.memory_address),
            usize::from_str_radix(self.dump_length.trim().trim_start_matches("0x"), 16).ok(),
        ) else {
            self.report_error("Enter a hexadecimal memory address and dump length");
            return;
        };
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.dump_memory(path, address, length, format) {
            Ok(()) => self.error = None,
            Err(error) => self.report_error(error),
        }
    }

    fn refresh_image(&mut self) {
        match framebuffer_image(&self.snapshot.framebuffer, self.show_border) {
            Ok(image) => self.image = image,
            Err(error) => self.report_error(error),
        }
    }

    fn send_key_changes(&mut self, changes: Vec<KeyChange>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        for change in changes {
            if let Err(error) = session.key(change.key, change.pressed) {
                self.report_error(error);
                break;
            }
        }
    }

    fn release_keys(&mut self) {
        let changes = self.mapper.release_all();
        self.send_key_changes(changes);
    }

    fn open_listing(&mut self) {
        let path = FileDialog::new()
            .set_title("Open Spectrum file")
            .add_filter("Spectrum files", &["txt", "sna", "z80", "tap"])
            .add_filter("TAP tapes", &["tap"])
            .add_filter("Snapshots", &["sna", "z80"])
            .add_filter("BASIC listings", &["txt"])
            .pick_file();
        self.open_path(path.as_deref());
    }

    fn open_path(&mut self, path: Option<&Path>) {
        let Some(path) = path else {
            return;
        };
        match load_file(path) {
            Ok(ImportedFile::Tape(tape)) => self.tape_command(Command::InsertTape(tape)),
            Ok(ImportedFile::Snapshot(snapshot)) => {
                let result = self
                    .session
                    .as_ref()
                    .ok_or(spectacular_control::session::CommandError::WorkerStopped)
                    .and_then(|session| session.command(Command::RestoreSnapshot(snapshot)));
                match result {
                    Ok(Reply::Completed) => {
                        self.error = None;
                        self.release_keys();
                        self.refresh();
                        self.refresh_registers();
                        self.snapshot_status = Some(format!("Loaded {} (paused)", path.display()));
                    }
                    Ok(reply) => {
                        self.report_error(format!("unexpected snapshot restore reply: {reply:?}"))
                    }
                    Err(error) => self.report_error(error),
                }
            }
            Ok(ImportedFile::BasicListing(listing)) => {
                let result = self
                    .session
                    .as_ref()
                    .ok_or(SessionError::WorkerStopped)
                    .and_then(|session| session.type_text(listing));
                match result {
                    Ok(()) => self.error = None,
                    Err(error) => self.report_error(error),
                }
            }
            Err(error) => self.report_error(format!("{}: {error}", path.display())),
        }
    }

    fn save_snapshot(&mut self, format: SnapshotFormat) {
        let extension = match format {
            SnapshotFormat::Sna => "sna",
            SnapshotFormat::Z80 => "z80",
        };
        let path = FileDialog::new()
            .set_title("Save portable snapshot")
            .add_filter("Snapshot", &[extension])
            .set_file_name(format!("snapshot.{extension}"))
            .save_file();
        self.save_snapshot_to_path(path.as_deref(), format);
    }

    fn save_snapshot_to_path(&mut self, path: Option<&Path>, format: SnapshotFormat) {
        let Some(path) = path else {
            return;
        };
        let Some(session) = self.session.as_ref() else {
            self.report_error("session worker stopped");
            return;
        };
        match session.save_snapshot(path, format) {
            Ok(()) => {
                self.error = None;
                self.snapshot_status = Some(format!("Saved {}", path.display()));
            }
            Err(error) => self.report_error(error),
        }
    }

    fn toggle_fullscreen(&mut self) -> Task<Message> {
        let Some(window_id) = self.window_id else {
            self.report_error("window is not ready for fullscreen");
            return Task::none();
        };
        self.fullscreen = !self.fullscreen;
        let mode = if self.fullscreen {
            window::Mode::Fullscreen
        } else {
            window::Mode::Windowed
        };
        window::set_mode(window_id, mode)
    }

    fn update_input_error(&mut self, error: Option<InputError>) {
        if self.reported_input_error == error {
            return;
        }
        self.reported_input_error = error;
        if let Some(error) = error {
            self.report_error(error);
        }
    }

    fn report_error(&mut self, error: impl ToString) {
        self.snapshot_status = None;
        let message = error.to_string();
        eprintln!("Spectacular GUI: {message}");
        self.error = Some(message);
    }
}

impl Drop for SpectacularApp {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            if let Err(error) = session.shutdown() {
                eprintln!("could not stop emulation session: {error}");
            }
        }
    }
}

fn subscription(_: &SpectacularApp) -> Subscription<Message> {
    Subscription::batch([
        window::frames().map(|_| Message::Refresh),
        window::open_events().map(Message::WindowOpened),
        event::listen_with(route_ui_event),
    ])
}

fn route_ui_event(event: Event, status: event::Status, _: window::Id) -> Option<Message> {
    match (event, status) {
        (event, event::Status::Ignored) => Some(Message::UiEvent(event)),
        (Event::Keyboard(_) | Event::Mouse(_), event::Status::Captured) => {
            Some(Message::ReleaseKeys)
        }
        _ => None,
    }
}

fn update(app: &mut SpectacularApp, message: Message) -> Task<Message> {
    match message {
        Message::TapeCommand(command) => app.tape_command(command),
        Message::Refresh => app.refresh(),
        Message::WindowOpened(id) => app.window_id = Some(id),
        Message::UiEvent(event @ Event::Keyboard(_)) => {
            return Task::batch(EDITOR_IDS.into_iter().map(operation::is_focused))
                .collect()
                .map(move |states| Message::KeyboardFocusResult {
                    event: event.clone(),
                    focused: states.into_iter().any(|focused| focused),
                });
        }
        Message::UiEvent(event) => return app.handle_event(event),
        Message::KeyboardFocusResult { event, focused } => {
            if focused {
                app.release_keys();
            } else {
                return app.handle_event(event);
            }
        }
        Message::Step => app.handle_command(Command::Step),
        Message::Resume => app.handle_command(Command::Resume),
        Message::Pause => app.handle_command(Command::Pause),
        Message::ToggleAspect => app.preserve_aspect = !app.preserve_aspect,
        Message::ToggleBorder => {
            app.show_border = !app.show_border;
            app.refresh_image();
        }
        Message::ToggleFullscreen => return app.toggle_fullscreen(),
        Message::OpenListing => app.open_listing(),
        Message::SaveSnapshot(format) => app.save_snapshot(format),
        Message::ReleaseKeys => app.release_keys(),
        Message::BreakpointAddress(value) => app.breakpoint_address = value,
        Message::BreakpointCondition(value) => app.breakpoint_condition = value,
        Message::CycleBreakpointKind => {
            app.breakpoint_kind = match app.breakpoint_kind {
                BreakpointKind::ProgramCounter => {
                    BreakpointKind::Watchpoint(AccessKind::MemoryRead)
                }
                BreakpointKind::Watchpoint(AccessKind::MemoryRead) => {
                    BreakpointKind::Watchpoint(AccessKind::MemoryWrite)
                }
                BreakpointKind::Watchpoint(AccessKind::MemoryWrite) => {
                    BreakpointKind::Watchpoint(AccessKind::PortInput)
                }
                BreakpointKind::Watchpoint(AccessKind::PortInput) => {
                    BreakpointKind::Watchpoint(AccessKind::PortOutput)
                }
                BreakpointKind::Watchpoint(AccessKind::PortOutput) => {
                    BreakpointKind::ProgramCounter
                }
            };
        }
        Message::AddBreakpoint => app.add_breakpoint(),
        Message::RemoveBreakpoint(id) => app.change_breakpoint(Command::RemoveBreakpoint { id }),
        Message::MemoryAddress(value) => app.memory_address = value,
        Message::MemoryValue(value) => app.memory_value = value,
        Message::ReadMemory => app.read_memory(),
        Message::WriteMemory => app.write_memory(),
        Message::StepOver => app.handle_command(Command::StepOver),
        Message::RunUntil => match parse_hex_u16(&app.breakpoint_address) {
            Some(address) => app.handle_command(Command::RunUntil { address }),
            None => app.report_error("Enter a hexadecimal target in the breakpoint address field"),
        },
        Message::RegisterName(value) => app.register_name = value,
        Message::RegisterValue(value) => app.register_value = value,
        Message::WriteRegister => app.write_register(),
        Message::EnableTrace => app.set_trace(true),
        Message::DisableTrace => app.set_trace(false),
        Message::DumpLength(value) => app.dump_length = value,
        Message::Dump(format) => app.dump_memory(format),
    }
    Task::none()
}

fn tape_block_label(index: usize, block: &TapeBlockInfo) -> String {
    let description = if let Some(header) = &block.header {
        let name: String = header
            .name
            .iter()
            .flat_map(|byte| std::ascii::escape_default(*byte))
            .map(char::from)
            .collect();
        format!(
            "{:?} \"{name}\" len {} params {:04X}/{:04X}",
            header.kind, header.data_length, header.param1, header.param2
        )
    } else {
        format!("flag {:02X}, {} raw bytes", block.flag, block.raw_length)
    };
    format!(
        "{}: {description}{}",
        index + 1,
        if block.checksum_valid {
            ""
        } else {
            " [bad XOR checksum]"
        }
    )
}

fn tape_panel(app: &SpectacularApp) -> Element<'_, Message> {
    let tape = app.snapshot.tape;
    if matches!(tape.transport, Transport::NoTape | Transport::Empty) {
        return column![
            text(format!("Tape: {:?}", tape.transport)).size(18),
            text("Open or drop a .tap file, enter LOAD \"\", then Play.").size(14),
        ]
        .spacing(4)
        .into();
    }
    let playing = tape.transport == Transport::Playing;
    let position = if tape.block_index < tape.block_count {
        format!("block {}/{}", tape.block_index + 1, tape.block_count)
    } else {
        "end of tape".to_owned()
    };
    let progress = if tape.transport == Transport::EndOfTape {
        1.0
    } else {
        tape.elapsed_tstates as f32 / tape.total_tstates.max(1) as f32
    };
    let mut modes = row![].spacing(6);
    for mode in [LoadMode::Realtime, LoadMode::Accelerated, LoadMode::Instant] {
        modes = modes.push(
            button(text(format!("{mode:?}"))).on_press_maybe(
                (!playing && tape.mode != mode)
                    .then_some(Message::TapeCommand(Command::SetTapeMode(mode))),
            ),
        );
    }
    let mut panel = column![
        text(format!("Tape: {:?} / {:?}", tape.mode, tape.transport)).size(18),
        modes,
        row![
            button("Play").on_press_maybe(
                (tape.transport == Transport::Stopped)
                    .then_some(Message::TapeCommand(Command::PlayTape))
            ),
            button("Stop")
                .on_press_maybe(playing.then_some(Message::TapeCommand(Command::StopTape))),
            button("Rewind").on_press(Message::TapeCommand(Command::RewindTape)),
        ]
        .spacing(6),
        text(format!(
            "{position}, {:?}, byte {} | {} / {} T-states",
            tape.phase, tape.byte_index, tape.elapsed_tstates, tape.total_tstates
        ))
        .size(14),
        progress_bar(0.0..=1.0, progress).girth(6),
    ]
    .spacing(4);
    if !app.snapshot.running && playing {
        panel = panel.push(text("CPU paused: press Run to advance the tape.").size(14));
    }
    if tape.mode == LoadMode::Instant {
        panel = panel.push(text(
            "Instant requires the recognized ROM loader and skips progressive effects; otherwise realtime pulses."
        ).size(14));
    }
    let mut blocks = column![].spacing(2);
    for (index, block) in app.tape_blocks.iter().enumerate() {
        let marker = if index == tape.block_index {
            "> "
        } else {
            "  "
        };
        blocks = blocks.push(
            button(text(format!("{marker}{}", tape_block_label(index, block))).size(13))
                .on_press(Message::TapeCommand(Command::SelectTapeBlock { index })),
        );
    }
    panel
        .push(scrollable(blocks).height((app.tape_blocks.len().min(3) * 32) as f32))
        .into()
}

fn view(app: &SpectacularApp) -> Element<'_, Message> {
    let toolbar = row![
        button("Aspect").on_press(Message::ToggleAspect),
        button(if app.show_border {
            "Hide border"
        } else {
            "Show border"
        })
        .on_press(Message::ToggleBorder),
        button(if app.fullscreen {
            "Windowed"
        } else {
            "Fullscreen"
        })
        .on_press(Message::ToggleFullscreen),
        button("Open file").on_press(Message::OpenListing),
    ]
    .spacing(8);

    let screen = container(
        image(app.image.clone())
            .width(Fill)
            .height(Fill)
            .expand(true)
            .content_fit(if app.preserve_aspect {
                ContentFit::Contain
            } else {
                ContentFit::Fill
            })
            .filter_method(image::FilterMethod::Nearest),
    )
    .width(Fill)
    .height(Fill);
    let display = column![screen, tape_panel(app)]
        .spacing(8)
        .width(FillPortion(3))
        .height(Fill);

    let stop = app.snapshot.debug_stop.as_ref().map_or_else(
        || "No debugger stop".to_owned(),
        |reason| format!("{reason:?}"),
    );
    let mut debugger_content = column![
        text("Debugger").size(22),
        text(format!(
            "Status: {}",
            if app.snapshot.running {
                "Running"
            } else {
                "Paused"
            }
        )),
        text(format!("PC (next instruction): {:04X}", app.registers.pc)),
        text(format!("SP (stack pointer): {:04X}", app.registers.sp)),
        text(format!(
            "Completed video frames: {}",
            app.snapshot.frame_number
        )),
        text("PC and SP are hexadecimal; sampled while running.").size(14),
        text(stop),
        row![
            button("Step").on_press(Message::Step),
            button("Step over").on_press(Message::StepOver),
            button("Run").on_press(Message::Resume),
            button("Pause").on_press(Message::Pause),
        ]
        .spacing(6),
        app.error.as_deref().map(text).unwrap_or_else(|| text("")),
    ]
    .spacing(8);
    let regs = &app.registers;
    let flags = regs.af.to_le_bytes()[0];
    debugger_content = debugger_content
        .push(text("Registers (hexadecimal)").size(18))
        .push(
            text(format!(
                "AF {:04X}  BC {:04X}  DE {:04X}  HL {:04X}",
                regs.af, regs.bc, regs.de, regs.hl
            ))
            .font(iced::Font::MONOSPACE),
        )
        .push(
            text(format!(
                "AF' {:04X} BC' {:04X} DE' {:04X} HL' {:04X}",
                regs.af_, regs.bc_, regs.de_, regs.hl_
            ))
            .font(iced::Font::MONOSPACE),
        )
        .push(
            text(format!(
                "IX {:04X} IY {:04X} WZ {:04X} I {:02X} R {:02X}",
                regs.ix, regs.iy, regs.wz, regs.i, regs.r
            ))
            .font(iced::Font::MONOSPACE),
        )
        .push(
            text(format!(
                "Flags S Z Y H X P/V N C: {}",
                (0..8)
                    .rev()
                    .map(|bit| if flags & (1 << bit) != 0 { '1' } else { '0' })
                    .collect::<String>()
            ))
            .font(iced::Font::MONOSPACE),
        )
        .push(text(format!(
            "IM {} IFF1 {} IFF2 {} HALT {}",
            regs.im, regs.iff1, regs.iff2, regs.halted
        )))
        .push(text(format!(
            "Q {:02X} P {} EI_PENDING {}",
            regs.q, regs.p, regs.ei_pending
        )))
        .push(
            text_input("Register (e.g. AF, PC, HL')", &app.register_name)
                .id(EDITOR_IDS[0])
                .on_input(Message::RegisterName),
        )
        .push(
            text_input("Value (hex)", &app.register_value)
                .id(EDITOR_IDS[1])
                .on_input(Message::RegisterValue),
        )
        .push(button("Write register").on_press(Message::WriteRegister))
        .push(text("Disassembly (* sampled PC, ? inferred)").size(14));
    for line in &app.disassembly {
        let bytes = line
            .bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        debugger_content = debugger_content.push(
            text(format!(
                "{}{} {:04X}  {:<11} {}",
                if line.address == app.registers.pc {
                    "*"
                } else {
                    " "
                },
                if line.boundary_is_heuristic { "?" } else { " " },
                line.address,
                bytes,
                line.text
            ))
            .font(iced::Font::MONOSPACE)
            .size(14),
        );
    }
    debugger_content = debugger_content
        .push(text("Breakpoints and watchpoints").size(18))
        .push(
            button(text(format!("Type: {:?}", app.breakpoint_kind)))
                .on_press(Message::CycleBreakpointKind),
        )
        .push(
            text_input("Address (hex)", &app.breakpoint_address)
                .id(EDITOR_IDS[2])
                .on_input(Message::BreakpointAddress),
        )
        .push(
            text_input("Condition (optional)", &app.breakpoint_condition)
                .id(EDITOR_IDS[3])
                .on_input(Message::BreakpointCondition),
        )
        .push(button("Add / update").on_press(Message::AddBreakpoint));
    debugger_content =
        debugger_content.push(button("Run until address above").on_press(Message::RunUntil));
    for breakpoint in &app.breakpoints {
        debugger_content = debugger_content.push(
            row![
                text(format!(
                    "#{}, {:?} {:04X} {}",
                    breakpoint.id.get(),
                    breakpoint.kind,
                    breakpoint.address,
                    breakpoint.condition.as_deref().unwrap_or("")
                )),
                button("Remove").on_press(Message::RemoveBreakpoint(breakpoint.id)),
            ]
            .spacing(6),
        );
    }
    let bytes = app
        .memory
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    debugger_content = debugger_content
        .push(text("Memory (hexadecimal)").size(18))
        .push(text(format!("{:04X}: {bytes}", app.memory_base)).font(iced::Font::MONOSPACE))
        .push(
            text_input("Address", &app.memory_address)
                .id(EDITOR_IDS[4])
                .on_input(Message::MemoryAddress),
        )
        .push(
            text_input("Byte", &app.memory_value)
                .id(EDITOR_IDS[5])
                .on_input(Message::MemoryValue),
        )
        .push(
            row![
                button("Read").on_press(Message::ReadMemory),
                button("Write byte").on_press(Message::WriteMemory),
            ]
            .spacing(6),
        )
        .push(
            text_input("Dump length (hex bytes)", &app.dump_length)
                .id(EDITOR_IDS[6])
                .on_input(Message::DumpLength),
        )
        .push(
            row![
                button("Dump raw").on_press(Message::Dump(MemoryDumpFormat::Raw)),
                button("Dump hex").on_press(Message::Dump(MemoryDumpFormat::Hex)),
            ]
            .spacing(6),
        )
        .push(text("Portable snapshots").size(18))
        .push(button("Save Z80 v3 (preferred)").on_press(Message::SaveSnapshot(SnapshotFormat::Z80)))
        .push(button("Save SNA").on_press(Message::SaveSnapshot(SnapshotFormat::Sna)))
        .push(text("SNA stores PC in two RAM stack bytes; IFF1 reloads from IFF2.").size(14))
        .push(text("Neither format saves hidden CPU/ULA state. Details: docs/TESTING.md, M6 snapshots.").size(14))
        .push(text(app.snapshot_status.as_deref().unwrap_or("")).size(14))
        .push(text("Trace (256 instructions)").size(18))
        .push(
            row![
                button("Enable / clear").on_press(Message::EnableTrace),
                button("Disable").on_press(Message::DisableTrace),
            ]
            .spacing(6),
        )
        .push(text(if app.trace_enabled {
            "Tracing enabled"
        } else {
            "Tracing disabled"
        }));
    for entry in &app.trace {
        let bytes = entry
            .bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        debugger_content = debugger_content.push(
            text(format!(
                "{:04X} {}{}  AF {:04X} BC {:04X} DE {:04X} HL {:04X} SP {:04X} PC {:04X}",
                entry.address,
                bytes,
                if entry.bytes_truncated { "..." } else { "" },
                entry.registers.af,
                entry.registers.bc,
                entry.registers.de,
                entry.registers.hl,
                entry.registers.sp,
                entry.registers.pc
            ))
            .font(iced::Font::MONOSPACE)
            .size(12),
        );
    }
    let debugger = container(scrollable(debugger_content))
        .width(FillPortion(2))
        .height(Fill);

    container(column![toolbar, row![display, debugger].spacing(10).height(Fill)].spacing(10))
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn read_registers(session: &Session) -> Result<Regs, Box<dyn Error>> {
    match session.command(Command::GetRegisters)? {
        Reply::Registers(registers) => Ok(registers),
        reply => Err(io::Error::other(format!("unexpected register reply: {reply:?}")).into()),
    }
}

fn parse_hex_u16(value: &str) -> Option<u16> {
    u16::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok()
}

fn framebuffer_image(
    framebuffer: &Framebuffer,
    show_border: bool,
) -> Result<image::Handle, crate::presentation::InvalidSurfaceSize> {
    let border = BorderSize::default();
    let width = if show_border {
        framebuffer.width()
    } else {
        framebuffer.width() - usize::from(border.left) - usize::from(border.right)
    };
    let height = if show_border {
        framebuffer.height()
    } else {
        framebuffer.height() - usize::from(border.top) - usize::from(border.bottom)
    };
    let mut pixels = vec![0; width * height];
    render_framebuffer(
        framebuffer,
        &mut pixels,
        width as u32,
        height as u32,
        show_border,
        false,
    )?;
    let rgba = pixels
        .into_iter()
        .flat_map(|pixel| {
            [
                ((pixel >> 16) & 0xFF) as u8,
                ((pixel >> 8) & 0xFF) as u8,
                (pixel & 0xFF) as u8,
                0xFF,
            ]
        })
        .collect::<Vec<_>>();
    Ok(image::Handle::from_rgba(width as u32, height as u32, rgba))
}

fn physical_key_code(physical: key::Physical) -> Option<key::Code> {
    match physical {
        key::Physical::Code(code) => Some(code),
        _ => None,
    }
}

fn host_key_from_logical(key: &Key) -> Option<HostKey> {
    match key {
        Key::Character(characters) => {
            let mut chars = characters.chars();
            match (chars.next(), chars.next()) {
                (Some(character), None) if character.is_ascii_graphic() => {
                    Some(HostKey::Character(character))
                }
                _ => None,
            }
        }
        Key::Named(key) => host_key_from_named(*key),
        Key::Unidentified => None,
    }
}

fn host_key_from_named(key: key::Named) -> Option<HostKey> {
    Some(match key {
        key::Named::Backspace => HostKey::Backspace,
        key::Named::Delete => HostKey::Delete,
        key::Named::Enter => HostKey::Enter,
        key::Named::Space => HostKey::Space,
        key::Named::Escape => HostKey::Escape,
        key::Named::ArrowLeft => HostKey::ArrowLeft,
        key::Named::ArrowRight => HostKey::ArrowRight,
        key::Named::ArrowUp => HostKey::ArrowUp,
        key::Named::ArrowDown => HostKey::ArrowDown,
        key::Named::F1 => HostKey::Function(1),
        key::Named::F2 => HostKey::Function(2),
        key::Named::F3 => HostKey::Function(3),
        key::Named::F4 => HostKey::Function(4),
        key::Named::F5 => HostKey::Function(5),
        key::Named::F6 => HostKey::Function(6),
        key::Named::F7 => HostKey::Function(7),
        key::Named::F8 => HostKey::Function(8),
        key::Named::F9 => HostKey::Function(9),
        key::Named::F10 => HostKey::Function(10),
        key::Named::F11 => HostKey::Function(11),
        key::Named::F12 => HostKey::Function(12),
        _ => return None,
    })
}

fn host_key_from_physical(physical: key::Physical) -> Option<HostKey> {
    let key::Physical::Code(code) = physical else {
        return None;
    };
    Some(match code {
        key::Code::KeyA => HostKey::Character('A'),
        key::Code::KeyB => HostKey::Character('B'),
        key::Code::KeyC => HostKey::Character('C'),
        key::Code::KeyD => HostKey::Character('D'),
        key::Code::KeyE => HostKey::Character('E'),
        key::Code::KeyF => HostKey::Character('F'),
        key::Code::KeyG => HostKey::Character('G'),
        key::Code::KeyH => HostKey::Character('H'),
        key::Code::KeyI => HostKey::Character('I'),
        key::Code::KeyJ => HostKey::Character('J'),
        key::Code::KeyK => HostKey::Character('K'),
        key::Code::KeyL => HostKey::Character('L'),
        key::Code::KeyM => HostKey::Character('M'),
        key::Code::KeyN => HostKey::Character('N'),
        key::Code::KeyO => HostKey::Character('O'),
        key::Code::KeyP => HostKey::Character('P'),
        key::Code::KeyQ => HostKey::Character('Q'),
        key::Code::KeyR => HostKey::Character('R'),
        key::Code::KeyS => HostKey::Character('S'),
        key::Code::KeyT => HostKey::Character('T'),
        key::Code::KeyU => HostKey::Character('U'),
        key::Code::KeyV => HostKey::Character('V'),
        key::Code::KeyW => HostKey::Character('W'),
        key::Code::KeyX => HostKey::Character('X'),
        key::Code::KeyY => HostKey::Character('Y'),
        key::Code::KeyZ => HostKey::Character('Z'),
        key::Code::Digit0 => HostKey::Character('0'),
        key::Code::Digit1 => HostKey::Character('1'),
        key::Code::Digit2 => HostKey::Character('2'),
        key::Code::Digit3 => HostKey::Character('3'),
        key::Code::Digit4 => HostKey::Character('4'),
        key::Code::Digit5 => HostKey::Character('5'),
        key::Code::Digit6 => HostKey::Character('6'),
        key::Code::Digit7 => HostKey::Character('7'),
        key::Code::Digit8 => HostKey::Character('8'),
        key::Code::Digit9 => HostKey::Character('9'),
        key::Code::Backspace => HostKey::Backspace,
        key::Code::Delete => HostKey::Delete,
        key::Code::Enter | key::Code::NumpadEnter => HostKey::Enter,
        key::Code::Space => HostKey::Space,
        key::Code::Escape => HostKey::Escape,
        key::Code::ArrowLeft => HostKey::ArrowLeft,
        key::Code::ArrowRight => HostKey::ArrowRight,
        key::Code::ArrowUp => HostKey::ArrowUp,
        key::Code::ArrowDown => HostKey::ArrowDown,
        key::Code::F1 => HostKey::Function(1),
        key::Code::F2 => HostKey::Function(2),
        key::Code::F3 => HostKey::Function(3),
        key::Code::F4 => HostKey::Function(4),
        key::Code::F5 => HostKey::Function(5),
        key::Code::F6 => HostKey::Function(6),
        key::Code::F7 => HostKey::Function(7),
        key::Code::F8 => HostKey::Function(8),
        key::Code::F9 => HostKey::Function(9),
        key::Code::F10 => HostKey::Function(10),
        key::Code::F11 => HostKey::Function(11),
        key::Code::F12 => HostKey::Function(12),
        key::Code::Quote => HostKey::Character('\''),
        key::Code::Comma => HostKey::Character(','),
        key::Code::Period => HostKey::Character('.'),
        key::Code::Semicolon => HostKey::Character(';'),
        key::Code::Slash => HostKey::Character('/'),
        key::Code::Minus => HostKey::Character('-'),
        key::Code::Equal => HostKey::Character('='),
        key::Code::BracketLeft => HostKey::Character('['),
        key::Code::BracketRight => HostKey::Character(']'),
        key::Code::Backslash => HostKey::Character('\\'),
        key::Code::Backquote => HostKey::Character('`'),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectacular_control::config::KeyboardConfig;
    use spectacular_core::{machine::Machine, memory::ROM_SIZE};

    #[test]
    fn tape_header_labels_escape_binary_names_and_show_metadata_and_checksum_warning() {
        let block = TapeBlockInfo {
            flag: 0,
            raw_length: 19,
            checksum_valid: false,
            header: Some(spectacular_core::formats::tap::Header {
                kind: spectacular_core::formats::tap::HeaderType::Code,
                name: [b'A', 0xFF, b'\n', 0, b' ', b' ', b' ', b' ', b' ', b' '],
                data_length: 6912,
                param1: 0x4000,
                param2: 0x8000,
            }),
        };
        let label = tape_block_label(0, &block);
        assert!(label.contains("Code \"A\\xff\\n\\x00"));
        assert!(label.contains("6912"));
        assert!(label.contains("4000/8000"));
        assert!(label.contains("bad XOR checksum"));
        assert!(!label.contains('\n'));
        assert_eq!(block.header.unwrap().name[1], 0xFF);
    }

    #[test]
    fn tape_open_drop_cancel_errors_and_controls_preserve_program_state() {
        let session = Session::spawn([0; ROM_SIZE]).unwrap();
        let mut app =
            SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default())).unwrap();
        let before = app
            .session
            .as_ref()
            .unwrap()
            .command(Command::CaptureSnapshot)
            .unwrap();
        let path =
            std::env::temp_dir().join(format!("spectacular-gui-tape-{}.TaP", std::process::id()));
        std::fs::write(&path, [3, 0, 0xFF, 0x42, 0xBD, 2, 0, 0x55, 0]).unwrap();
        let _ = update(
            &mut app,
            Message::UiEvent(Event::Window(window::Event::FileDropped(path.clone()))),
        );
        assert!(app.error.is_none());
        assert_eq!(app.tape_blocks.len(), 2);
        assert!(!app.tape_blocks[1].checksum_valid);
        assert_eq!(app.snapshot.tape.transport, Transport::Stopped);
        assert!(!app.snapshot.running);
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .command(Command::CaptureSnapshot)
                .unwrap(),
            before
        );
        let metadata = app.tape_blocks.clone();
        app.open_path(None);
        std::fs::write(&path, [3, 0, 0xFF]).unwrap();
        app.open_path(Some(&path));
        assert!(app
            .error
            .as_deref()
            .unwrap()
            .contains(&path.display().to_string()));
        assert_eq!(app.tape_blocks, metadata);
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .command(Command::CaptureSnapshot)
                .unwrap(),
            before
        );
        let _ = update(&mut app, Message::TapeCommand(Command::PlayTape));
        assert_eq!(app.snapshot.tape.transport, Transport::Playing);
        assert!(!app.snapshot.running);
        let _ = update(
            &mut app,
            Message::TapeCommand(Command::SetTapeMode(LoadMode::Instant)),
        );
        assert!(app.error.is_some());
        assert_eq!(app.snapshot.tape.mode, LoadMode::Accelerated);
        let _ = update(&mut app, Message::TapeCommand(Command::StopTape));
        let _ = update(
            &mut app,
            Message::TapeCommand(Command::SetTapeMode(LoadMode::Instant)),
        );
        assert!(app.error.is_none());
        assert_eq!(app.snapshot.tape.mode, LoadMode::Instant);
        let _ = update(
            &mut app,
            Message::TapeCommand(Command::SelectTapeBlock { index: 1 }),
        );
        assert_eq!(app.snapshot.tape.block_index, 1);
        let _ = update(&mut app, Message::TapeCommand(Command::RewindTape));
        assert_eq!(app.snapshot.tape.block_index, 0);
        let _ = update(&mut app, Message::TapeCommand(Command::PlayTape));
        for _ in 0..500 {
            app.session.as_ref().unwrap().run_frame().unwrap();
        }
        app.session
            .as_ref()
            .unwrap()
            .command(Command::GetTape)
            .unwrap();
        app.refresh();
        assert_eq!(app.snapshot.tape.transport, Transport::EndOfTape);
        let _ = update(&mut app, Message::TapeCommand(Command::PlayTape));
        assert!(app.error.as_deref().unwrap().contains("end of tape"));
        let _ = update(&mut app, Message::TapeCommand(Command::RewindTape));
        assert_eq!(app.snapshot.tape.transport, Transport::Stopped);
        assert_eq!(app.snapshot.tape.block_index, 0);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn snapshot_open_drop_save_and_cancellation_use_session_state() {
        let session = Session::spawn([0; ROM_SIZE]).unwrap();
        let mut app =
            SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default())).unwrap();
        let mut state = spectacular_core::formats::snapshot::Snapshot::default();
        state.regs.pc = 0x8000;
        state.regs.sp = 0xFF00;
        state.ram[0] = 0x80;
        state.ram[0x1800] = 7;
        state.ram[0x4000..0x4003].copy_from_slice(&[0xC3, 0, 0x80]);
        let path = std::env::temp_dir().join(format!(
            "spectacular-gui-snapshot-{}.Z80",
            std::process::id()
        ));
        std::fs::write(&path, SnapshotFormat::Z80.encode(&state).unwrap()).unwrap();
        let _ = update(
            &mut app,
            Message::UiEvent(Event::Window(window::Event::FileDropped(path.clone()))),
        );
        assert_eq!(app.registers.pc, 0x8000);
        assert!(app
            .disassembly
            .iter()
            .any(|line| line.address == 0x8000 && line.text.starts_with("JP")));
        assert!(!app.snapshot.running);
        assert_eq!(app.snapshot.framebuffer.pixel(48, 48), Some([0xD7; 3]));
        assert!(app.error.is_none());
        app.session
            .as_ref()
            .unwrap()
            .command(Command::SetRegister16 {
                register: Register16::Pc,
                value: 0x4000,
            })
            .unwrap();
        app.open_path(Some(&path));
        assert_eq!(app.registers.pc, 0x8000);
        let before = app
            .session
            .as_ref()
            .unwrap()
            .command(Command::CaptureSnapshot)
            .unwrap();
        app.open_path(None);
        app.save_snapshot_to_path(None, SnapshotFormat::Z80);
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .command(Command::CaptureSnapshot)
                .unwrap(),
            before
        );
        app.save_snapshot_to_path(Some(&path), SnapshotFormat::Sna);
        assert_eq!(std::fs::read(&path).unwrap().len(), 49_179);
        assert!(app.snapshot_status.as_deref().unwrap().contains("Saved"));
        app.save_snapshot_to_path(Some(&std::env::temp_dir()), SnapshotFormat::Z80);
        assert!(app.error.as_deref().unwrap().contains("snapshot"));
        assert!(app.snapshot_status.is_none());
        std::fs::write(&path, [0; 20]).unwrap();
        app.open_path(Some(&path));
        assert!(app.error.is_some());
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .command(Command::CaptureSnapshot)
                .unwrap(),
            before
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn register_edit_preserves_other_registers_and_trace_records_steps() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                bc: 0x1234,
                ..Regs::default()
            }))
            .expect("set initial registers");
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        app.session
            .as_ref()
            .unwrap()
            .command(Command::SetRegister16 {
                register: Register16::Bc,
                value: 0x5678,
            })
            .expect("change register after GUI sample");
        let _ = update(&mut app, Message::RegisterName("AF".into()));
        let _ = update(&mut app, Message::RegisterValue("ABCD".into()));
        let _ = update(&mut app, Message::WriteRegister);
        let regs = read_registers(app.session.as_ref().unwrap()).unwrap();
        assert_eq!((regs.af, regs.bc, regs.pc), (0xABCD, 0x5678, 0x4000));
        let _ = update(&mut app, Message::RegisterName("I".into()));
        let _ = update(&mut app, Message::RegisterValue("42".into()));
        let _ = update(&mut app, Message::WriteRegister);
        assert_eq!(
            read_registers(app.session.as_ref().unwrap()).unwrap().i,
            0x42
        );
        let _ = update(&mut app, Message::RegisterValue("100".into()));
        let _ = update(&mut app, Message::WriteRegister);
        assert!(app.error.is_some());
        assert_eq!(
            read_registers(app.session.as_ref().unwrap()).unwrap().i,
            0x42
        );
        let _ = update(&mut app, Message::EnableTrace);
        let _ = update(&mut app, Message::Step);
        app.refresh_trace();
        assert_eq!(app.trace.len(), 1);
        assert_eq!(app.trace[0].address, 0x4000);
    }

    #[test]
    fn dump_controls_reject_invalid_ranges_and_report_file_errors() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let mut app =
            SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default())).unwrap();
        let path = std::env::temp_dir();
        let _ = update(&mut app, Message::MemoryAddress("FFFF".into()));
        let _ = update(&mut app, Message::DumpLength("2".into()));
        app.dump_to_path(&path, MemoryDumpFormat::Raw);
        assert!(app.error.as_deref().unwrap().contains("range"));
        let _ = update(&mut app, Message::MemoryAddress("4000".into()));
        let _ = update(&mut app, Message::DumpLength("1".into()));
        app.dump_to_path(&path, MemoryDumpFormat::Hex);
        assert!(app.error.as_deref().unwrap().contains("dump"));
    }

    fn read_keyboard_row(session: &Session, row: u8) -> u8 {
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                af: u16::from(row) << 8,
                ..Regs::default()
            }))
            .expect("select keyboard row");
        session.command(Command::Step).expect("execute IN A,(FE)");
        (read_registers(session).expect("read result").af >> 8) as u8
    }

    #[test]
    fn breakpoint_controls_use_authoritative_state_and_report_errors() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        let _ = update(&mut app, Message::BreakpointAddress("4000".into()));
        let _ = update(&mut app, Message::BreakpointCondition("A == 1".into()));
        let _ = update(&mut app, Message::AddBreakpoint);
        assert_eq!(app.breakpoints.len(), 1);
        assert_eq!(app.breakpoints[0].condition.as_deref(), Some("A == 1"));
        let id = app.breakpoints[0].id;
        let _ = update(&mut app, Message::BreakpointCondition("invalid".into()));
        let _ = update(&mut app, Message::AddBreakpoint);
        assert!(app.error.is_some());
        app.refresh_breakpoints();
        assert_eq!(app.breakpoints[0].condition.as_deref(), Some("A == 1"));
        let _ = update(&mut app, Message::RemoveBreakpoint(id));
        assert!(app.breakpoints.is_empty());
    }

    #[test]
    fn breakpoint_kind_control_installs_all_watchpoint_types() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let mut app =
            SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default())).unwrap();
        let _ = update(&mut app, Message::BreakpointAddress("1234".into()));
        for kind in [
            AccessKind::MemoryRead,
            AccessKind::MemoryWrite,
            AccessKind::PortInput,
            AccessKind::PortOutput,
        ] {
            let _ = update(&mut app, Message::CycleBreakpointKind);
            let _ = update(&mut app, Message::AddBreakpoint);
            assert!(app
                .breakpoints
                .iter()
                .any(|entry| entry.address == 0x1234
                    && entry.kind == BreakpointKind::Watchpoint(kind)));
        }
        let _ = update(&mut app, Message::CycleBreakpointKind);
        assert_eq!(app.breakpoint_kind, BreakpointKind::ProgramCounter);
    }

    #[test]
    fn memory_controls_read_write_and_report_rom_protection() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        let _ = update(&mut app, Message::MemoryAddress("4000".into()));
        let _ = update(&mut app, Message::MemoryValue("42".into()));
        let _ = update(&mut app, Message::WriteMemory);
        assert_eq!(app.memory[0], 0x42);
        let _ = update(&mut app, Message::MemoryAddress("0000".into()));
        let _ = update(&mut app, Message::WriteMemory);
        assert!(app.error.is_some());
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .command(Command::Peek { address: 0 }),
            Ok(Reply::Byte(0))
        );
    }

    #[test]
    fn captured_editor_events_release_spectrum_keys_without_forwarding_them() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        for (address, value) in [(0x4000, 0xDB), (0x4001, 0xFE)] {
            session
                .command(Command::Poke { address, value })
                .expect("write instruction");
        }
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        let changes = app.mapper.key_down_with_identity(
            HostKey::Character('P'),
            HostKey::Character('P'),
            Some(HostKey::Character('P')),
        );
        app.send_key_changes(changes);
        let captured = Event::Keyboard(KeyboardEvent::KeyPressed {
            key: Key::Character("x".into()),
            modified_key: Key::Character("x".into()),
            physical_key: key::Physical::Code(key::Code::KeyX),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: Some("x".into()),
            repeat: false,
        });
        let message = route_ui_event(captured, event::Status::Captured, window::Id::unique())
            .expect("captured key triggers release");
        assert!(matches!(message, Message::ReleaseKeys));
        let _ = update(&mut app, message);
        assert_ne!(
            read_keyboard_row(app.session.as_ref().unwrap(), 0xDF) & 1,
            0
        );
    }

    #[test]
    fn ignored_editor_key_is_not_forwarded_when_editor_is_focused() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        for (address, value) in [(0x4000, 0xDB), (0x4001, 0xFE)] {
            session.command(Command::Poke { address, value }).unwrap();
        }
        let mut app =
            SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default())).unwrap();
        let event = Event::Keyboard(KeyboardEvent::KeyPressed {
            key: Key::Named(key::Named::F1),
            modified_key: Key::Named(key::Named::F1),
            physical_key: key::Physical::Code(key::Code::KeyP),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        });
        let _ = update(
            &mut app,
            Message::KeyboardFocusResult {
                event,
                focused: true,
            },
        );
        assert_ne!(
            read_keyboard_row(app.session.as_ref().unwrap(), 0xDF) & 1,
            0
        );
    }

    #[test]
    fn shifted_quote_press_and_release_reach_the_spectrum_keyboard() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        for (address, value) in [(0x4000, 0xDB), (0x4001, 0xFE)] {
            session
                .command(Command::Poke { address, value })
                .expect("write port input instruction");
        }
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        let physical_key = key::Physical::Code(key::Code::Quote);
        let _ = app.handle_event(Event::Keyboard(KeyboardEvent::KeyPressed {
            key: Key::Character("'".into()),
            modified_key: Key::Character("\"".into()),
            physical_key,
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::SHIFT,
            text: Some("\"".into()),
            repeat: false,
        }));
        let session = app.session.as_ref().expect("active session");
        assert_eq!(read_keyboard_row(session, 0xDF) & 1, 0, "P is held");
        assert_eq!(
            read_keyboard_row(session, 0x7F) & 2,
            0,
            "Symbol Shift is held"
        );
        let _ = app.handle_event(Event::Keyboard(KeyboardEvent::KeyReleased {
            key: Key::Character("'".into()),
            modified_key: Key::Character("'".into()),
            physical_key,
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
        }));
        let session = app.session.as_ref().expect("active session");
        assert_ne!(read_keyboard_row(session, 0xDF) & 1, 0, "P is released");
        assert_ne!(
            read_keyboard_row(session, 0x7F) & 2,
            0,
            "Symbol Shift is released"
        );
    }

    #[test]
    fn debugger_registers_refresh_while_running() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        let session = app.session.as_ref().expect("active session");
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                sp: 0x9000,
                ..Regs::default()
            }))
            .expect("set registers");
        session.command(Command::Resume).expect("resume emulation");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while session.snapshot().expect("read snapshot").frame_number == 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "frame did not complete"
            );
            std::thread::yield_now();
        }
        app.refresh();
        assert_eq!(app.registers.sp, 0x9000);
    }

    #[test]
    fn debugger_disassembles_sampled_pc_without_executing() {
        let session = Session::spawn([0; ROM_SIZE]).expect("start session");
        for (address, value) in [(0x4000, 0x3E), (0x4001, 0x42), (0x4002, 0x00)] {
            session
                .command(Command::Poke { address, value })
                .expect("write instruction");
        }
        session
            .command(Command::SetRegisters(Regs {
                pc: 0x4000,
                ..Regs::default()
            }))
            .expect("set PC");
        let mut app = SpectacularApp::new(session, HostKeyMapper::new(KeyboardConfig::default()))
            .expect("create application");
        app.refresh_disassembly();
        let current = app
            .disassembly
            .iter()
            .find(|line| line.address == 0x4000)
            .expect("current instruction");
        assert_eq!(current.bytes, [0x3E, 0x42]);
        assert_eq!(current.text, "LD A, 0x42");
        assert_eq!(
            read_registers(app.session.as_ref().expect("active session"))
                .expect("read PC")
                .pc,
            0x4000
        );
    }

    #[test]
    fn iced_key_events_preserve_symbolic_and_positional_mapping() {
        assert_eq!(
            host_key_from_logical(&Key::Character("\"".into())),
            Some(HostKey::Character('"'))
        );
        assert_eq!(
            host_key_from_logical(&Key::Named(key::Named::ArrowRight)),
            Some(HostKey::ArrowRight)
        );
        assert_eq!(
            host_key_from_physical(key::Physical::Code(key::Code::KeyQ)),
            Some(HostKey::Character('Q'))
        );
        assert_eq!(
            host_key_from_physical(key::Physical::Code(key::Code::Digit7)),
            Some(HostKey::Character('7'))
        );
    }

    #[test]
    fn framebuffer_image_respects_the_border_option() {
        let machine = Machine::new([0; ROM_SIZE]);
        let with_border =
            framebuffer_image(machine.framebuffer(), true).expect("convert bordered image");
        let without_border =
            framebuffer_image(machine.framebuffer(), false).expect("convert cropped image");

        assert!(matches!(
            with_border,
            image::Handle::Rgba {
                width: 352,
                height: 296,
                ..
            }
        ));
        assert!(matches!(
            without_border,
            image::Handle::Rgba {
                width: 256,
                height: 192,
                ..
            }
        ));
    }
}
