//! The deterministic 48K machine.

use crate::bus::Bus;
use crate::condition::Condition;
use crate::debugger::{
    AccessHit, AccessKind, BreakpointId, BreakpointInfo, Debugger, DebuggerError,
    DebuggerFrameResult, DebuggerRun, DebuggerRunResult, DisassemblyLine, StepOverKind, StopReason,
    TraceBuffer, TraceEntry, Watchpoint, MAX_DEBUGGER_BATCH_STEPS, MAX_DISASSEMBLY_LINES,
    MAX_TRACE_INSTRUCTION_BYTES,
};
use crate::input_queue::{InputError, InputQueue};
use crate::keyboard::{Key, Keyboard};
use crate::memory::{Memory, MemoryError, ROM_SIZE};
use crate::tape::Deck;
use crate::ula::{BorderSize, Framebuffer, Palette, SpeakerEvent, Ula};
use crate::z80::{disassemble, flag, Cpu, InterruptLines, Regs};
use crate::TSTATES_PER_FRAME_48K;
use spectacular_formats::{
    snapshot::{Snapshot, SnapshotRegisters},
    FormatError,
};
use std::{error::Error, fmt};

const FRAME_INTERRUPT_TSTATES_48K: u32 = 32;
const ROM_KEY_INPUT_ADDRESS_48K: u16 = 0x10A8;

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use spectacular_formats::snapshot::{Snapshot, SnapshotRegisters};

    fn image() -> Snapshot {
        let mut snapshot = Snapshot {
            regs: SnapshotRegisters {
                af: 0x1234,
                bc: 0x5678,
                de: 0x9ABC,
                hl: 0xDEF0,
                af_alt: 0x1122,
                bc_alt: 0x3344,
                de_alt: 0x5566,
                hl_alt: 0x7788,
                ix: 0x9900,
                iy: 0xAABB,
                sp: 0xFF00,
                pc: 0x8000,
                i: 0x3F,
                r: 0xFE,
                iff1: false,
                iff2: true,
                im: 2,
            },
            border: 5,
            frame_phase: Some(17472),
            ..Snapshot::default()
        };
        snapshot.ram[0] = 0x80;
        snapshot.ram[0x1800] = 7;
        // LD A,0; LD (0x4000),A; JP 0x8000.
        snapshot.ram[0x4000..0x4008].copy_from_slice(&[0x3E, 0, 0x32, 0, 0x40, 0xC3, 0, 0x80]);
        snapshot
    }

    #[test]
    fn capture_and_both_encoders_do_not_modify_the_machine() {
        let mut machine = Machine::new([0xA5; ROM_SIZE]);
        machine.restore_snapshot(&image()).unwrap();
        machine.cpu.regs.halted = true;
        machine.cpu.regs.ei_pending = true;
        machine.cpu.regs.wz = 0x1234;
        machine.key(Key::Space, true);
        machine.type_text("HELLO").unwrap();
        let before = machine.clone();
        let captured = machine.snapshot();
        spectacular_formats::sna::write(&captured).unwrap();
        spectacular_formats::z80::write(&captured).unwrap();
        assert_eq!(machine, before);
        assert_eq!(captured, image());
    }

    #[test]
    fn restore_resets_execution_input_and_trace_but_preserves_user_configuration() {
        let mut machine = Machine::with_border_size(
            [0xA5; ROM_SIZE],
            BorderSize {
                left: 1,
                right: 2,
                top: 3,
                bottom: 4,
            },
        );
        let mut palette = Palette::default();
        palette.colors[5] = [1, 2, 3];
        machine.set_palette(palette);
        machine.set_trace_capacity(Some(2)).unwrap();
        machine.cpu.step_with_interrupts(
            &mut crate::bus::FlatBus::default(),
            InterruptLines {
                nmi: true,
                int_data: None,
            },
        );
        machine.cpu.regs.wz = 123;
        machine.cpu.regs.q = 1;
        machine.cpu.regs.p = true;
        machine.cpu.regs.halted = true;
        machine.cpu.regs.ei_pending = true;
        machine.step();
        assert!(!machine.trace_entries().is_empty());
        let id = machine.add_pc_breakpoint(0x8000).unwrap();
        let watch = machine
            .add_watchpoint(AccessKind::MemoryWrite, 0x4000)
            .unwrap();
        assert!(machine.check_pc_breakpoint(0x8000).is_some());
        let breakpoints = machine.breakpoints();
        machine.key(Key::Space, true);
        machine.type_text("TEST").unwrap();
        machine.key_request_pending = true;
        machine.ula.write_port(0xFE, 1, 0x1F);
        machine.active_frame_target = Some(69888);
        machine.frames_rendered = 99;

        machine.restore_snapshot(&image()).unwrap();
        assert_eq!(machine.snapshot(), image());
        assert_eq!(machine.peek(0), 0xA5);
        assert_eq!(machine.breakpoints(), breakpoints);
        assert_eq!(machine.keyboard, Keyboard::default());
        assert_eq!(machine.input_queue, InputQueue::default());
        assert!(!machine.key_request_pending);
        assert!(machine.trace_entries().is_empty());
        assert_eq!(machine.tstates(), 17472);
        assert_eq!(machine.frames_rendered, 0);
        assert_eq!(machine.active_frame_target, None);
        assert!(!machine.speaker_level() && !machine.mic_level());
        assert!(machine.take_speaker_events().is_empty());
        let regs = machine.regs();
        assert_eq!(
            (regs.wz, regs.q, regs.p, regs.halted, regs.ei_pending),
            (0, 0, false, false, false)
        );
        let mut reset_cpu = Cpu::new();
        reset_cpu.regs = regs;
        assert_eq!(machine.cpu, reset_cpu);
        assert_eq!(machine.framebuffer().width(), 259);
        assert_eq!(machine.framebuffer().pixel(0, 0), Some([1, 2, 3]));
        assert_eq!(machine.framebuffer().pixel(1, 3), Some([0xD7; 3]));
        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::ProgramCounterBreakpoint {
                breakpoint_id: id,
                address: 0x8000,
            })
        );
        machine.remove_breakpoint(id);
        machine.remove_breakpoint(watch);
        machine.step();
        assert_eq!(machine.trace_entries().len(), 1);
        machine.run_frame();
        assert_eq!(machine.peek(0x4000), 0);
        assert_eq!(machine.framebuffer().pixel(1, 3), Some([0; 3]));
        assert_eq!(machine.frames_rendered, 1);
    }

    #[test]
    fn invalid_restore_is_transactional_and_absent_phase_starts_at_zero() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.key(Key::A, true);
        machine.run_frame();
        let before = machine.clone();
        let mut snapshot = image();
        snapshot.regs.im = 3;
        assert!(machine.restore_snapshot(&snapshot).is_err());
        assert_eq!(machine, before);
        snapshot.regs.im = 2;
        snapshot.frame_phase = Some(69888);
        assert!(machine.restore_snapshot(&snapshot).is_err());
        assert_eq!(machine, before);
        snapshot.frame_phase = None;
        machine.restore_snapshot(&snapshot).unwrap();
        assert_eq!(machine.tstates(), 0);
    }
}

/// An error setting invalid processor registers through the debugger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// The interrupt mode must be 0, 1, or 2.
    InvalidInterruptMode(u8),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInterruptMode(mode) => {
                write!(
                    formatter,
                    "invalid Z80 interrupt mode {mode}; expected 0, 1, or 2"
                )
            }
        }
    }
}

impl Error for RegisterError {}

/// A 48K Spectrum CPU, memory map, and T-state counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    cpu: Cpu,
    input_queue: InputQueue,
    keyboard: Keyboard,
    memory: Memory,
    tape: Deck,
    original_48k_rom: bool,
    debugger: Debugger,
    ula: Ula,
    tstates: u64,
    next_frame_tstate: u64,
    active_frame_target: Option<u64>,
    frames_rendered: u64,
    key_request_pending: bool,
}

impl Machine {
    /// Capture all standard snapshot fields at the current instruction boundary.
    ///
    /// Does not advance time, touch the CPU bus or modify hidden execution state.
    pub fn snapshot(&self) -> Snapshot {
        let regs = &self.cpu.regs;
        Snapshot {
            regs: SnapshotRegisters {
                af: regs.af,
                bc: regs.bc,
                de: regs.de,
                hl: regs.hl,
                af_alt: regs.af_,
                bc_alt: regs.bc_,
                de_alt: regs.de_,
                hl_alt: regs.hl_,
                ix: regs.ix,
                iy: regs.iy,
                sp: regs.sp,
                pc: regs.pc,
                i: regs.i,
                r: regs.r,
                iff1: regs.iff1,
                iff2: regs.iff2,
                im: regs.im,
            },
            ram: self.memory.snapshot_ram(),
            border: self.ula.border_color(),
            frame_phase: Some(self.frame_tstate()),
        }
    }

    /// Restore validated portable state without executing an instruction.
    ///
    /// Preserves ROM, palette, border dimensions, breakpoints and trace capacity.
    /// Resets hidden CPU/ULA latches, input, trace entries and frame history.
    /// Inserted tape and load mode remain; playback stops and rewinds.
    /// The new timeline starts at the encoded phase, or zero when absent.
    /// Validation errors leave the complete machine unchanged.
    pub fn restore_snapshot(&mut self, snapshot: &Snapshot) -> Result<(), FormatError> {
        snapshot.validate()?;
        let regs = &snapshot.regs;
        let mut cpu = Cpu::new();
        cpu.regs = Regs {
            af: regs.af,
            bc: regs.bc,
            de: regs.de,
            hl: regs.hl,
            af_: regs.af_alt,
            bc_: regs.bc_alt,
            de_: regs.de_alt,
            hl_: regs.hl_alt,
            ix: regs.ix,
            iy: regs.iy,
            sp: regs.sp,
            pc: regs.pc,
            i: regs.i,
            r: regs.r,
            iff1: regs.iff1,
            iff2: regs.iff2,
            im: regs.im,
            ..Regs::default()
        };
        let ram = snapshot.ram.clone();
        self.cpu = cpu;
        self.memory.replace_ram(ram);
        self.ula.restore_snapshot(&self.memory, snapshot.border);
        self.input_queue = InputQueue::default();
        self.keyboard = Keyboard::default();
        self.debugger.reset_execution();
        self.tape.rewind();
        self.tstates = u64::from(snapshot.frame_phase.unwrap_or(0));
        self.next_frame_tstate = u64::from(TSTATES_PER_FRAME_48K);
        self.active_frame_target = None;
        self.frames_rendered = 0;
        self.key_request_pending = false;
        Ok(())
    }

    /// Creates a machine from a validated 16 KiB ROM image.
    pub fn new(rom: [u8; ROM_SIZE]) -> Self {
        Self::with_border_size(rom, BorderSize::default())
    }

    /// Creates a machine with a custom visible border size.
    pub fn with_border_size(rom: [u8; ROM_SIZE], border_size: BorderSize) -> Self {
        Self {
            cpu: Cpu::new(),
            input_queue: InputQueue::default(),
            keyboard: Keyboard::default(),
            memory: Memory::new(rom),
            tape: Deck::default(),
            original_48k_rom: original_48k_rom(&rom),
            debugger: Debugger::default(),
            ula: Ula::with_border_size(border_size),
            tstates: 0,
            next_frame_tstate: u64::from(TSTATES_PER_FRAME_48K),
            active_frame_target: None,
            frames_rendered: 0,
            key_request_pending: false,
        }
    }

    /// Inspect inserted media and coherent transport/progress without advancing time.
    pub fn tape(&self) -> &Deck {
        &self.tape
    }

    /// Operate the deck without implicitly running or resetting the CPU.
    pub fn tape_mut(&mut self) -> &mut Deck {
        &mut self.tape
    }

    /// Replaces the ULA palette used for subsequent frames.
    pub fn set_palette(&mut self, palette: Palette) {
        self.ula.set_palette(palette);
    }

    /// Reads memory without advancing time or invoking CPU bus handlers.
    pub fn peek(&self, address: u16) -> u8 {
        self.memory.read(address)
    }

    /// Writes RAM without advancing time; protected ROM writes return an error.
    pub fn poke(&mut self, address: u16, value: u8) -> Result<(), MemoryError> {
        self.memory.poke(address, value)
    }

    /// Returns a copy of the complete architectural and hidden CPU register state.
    pub fn regs(&self) -> Regs {
        self.cpu.regs.clone()
    }

    /// Replaces the complete CPU register state without executing an instruction.
    pub fn set_regs(&mut self, regs: &Regs) -> Result<(), RegisterError> {
        if regs.im > 2 {
            return Err(RegisterError::InvalidInterruptMode(regs.im));
        }
        self.cpu.regs.clone_from(regs);
        Ok(())
    }

    /// Adds a PC breakpoint, reusing an existing breakpoint at the same address.
    pub fn add_pc_breakpoint(&mut self, address: u16) -> Result<BreakpointId, DebuggerError> {
        self.debugger.add_pc_breakpoint(address, None)
    }

    /// Adds or replaces a PC breakpoint condition, evaluated before execution.
    pub fn add_conditional_pc_breakpoint(
        &mut self,
        address: u16,
        expression: &str,
    ) -> Result<BreakpointId, DebuggerError> {
        let condition = Condition::parse(expression).map_err(DebuggerError::InvalidCondition)?;
        self.debugger.add_pc_breakpoint(address, Some(condition))
    }

    /// Adds an exact-address CPU bus watchpoint, reusing an identical one.
    pub fn add_watchpoint(
        &mut self,
        kind: AccessKind,
        address: u16,
    ) -> Result<BreakpointId, DebuggerError> {
        self.debugger.add_watchpoint(kind, address, None)
    }

    /// Adds or replaces a watchpoint condition, evaluated after the instruction.
    pub fn add_conditional_watchpoint(
        &mut self,
        kind: AccessKind,
        address: u16,
        expression: &str,
    ) -> Result<BreakpointId, DebuggerError> {
        let condition = Condition::parse(expression).map_err(DebuggerError::InvalidCondition)?;
        self.debugger.add_watchpoint(kind, address, Some(condition))
    }

    /// Removes a PC breakpoint or watchpoint by ID.
    pub fn remove_breakpoint(&mut self, id: BreakpointId) -> bool {
        self.debugger.remove_breakpoint(id)
    }

    /// Lists installed breakpoints and watchpoints in identifier order.
    pub fn breakpoints(&self) -> Vec<BreakpointInfo> {
        self.debugger.breakpoints()
    }

    /// Enables a bounded trace or disables and clears it when passed `None`.
    pub fn set_trace_capacity(&mut self, capacity: Option<usize>) -> Result<(), DebuggerError> {
        self.debugger.trace.set_capacity(capacity)
    }

    /// Returns retained trace entries from oldest to newest without advancing time.
    pub fn trace_entries(&self) -> Vec<TraceEntry> {
        self.debugger.trace.entries()
    }

    /// Disassembles one instruction using side-effect-free memory reads.
    pub fn disassemble_at(&self, address: u16) -> Result<DisassemblyLine, DebuggerError> {
        self.decoded_disassembly_line(address, false)
            .ok_or(DebuggerError::UndecodableInstruction { address })
    }

    /// Disassembles a bounded window around an address.
    ///
    /// Preceding instruction boundaries are heuristic because Z80 instructions
    /// are variable length; such rows are marked with `boundary_is_heuristic`.
    pub fn disassemble_around(
        &self,
        address: u16,
        lines_before: usize,
        lines_after: usize,
    ) -> Result<Vec<DisassemblyLine>, DebuggerError> {
        let line_count = lines_before.saturating_add(lines_after).saturating_add(1);
        if line_count > MAX_DISASSEMBLY_LINES {
            return Err(DebuggerError::TooManyDisassemblyLines(line_count));
        }

        let anchor = self.disassemble_at(address)?;
        let mut preceding = Vec::with_capacity(lines_before);
        let mut preceding_end = address;
        for _ in 0..lines_before {
            let line = self.preceding_disassembly_line(preceding_end);
            preceding_end = line.address;
            preceding.push(line);
        }
        preceding.reverse();

        let mut lines = preceding;
        let mut next_address = address.wrapping_add(anchor.bytes.len() as u16);
        lines.push(anchor);
        for _ in 0..lines_after {
            let line = self
                .decoded_disassembly_line(next_address, false)
                .unwrap_or_else(|| self.data_disassembly_line(next_address, false));
            next_address = next_address.wrapping_add(line.bytes.len() as u16);
            lines.push(line);
        }
        Ok(lines)
    }

    /// Checks debugger stops, then executes at most one instruction.
    ///
    /// PC breakpoints stop before execution. Bus watchpoints stop after the
    /// instruction completes. Resuming from a PC breakpoint skips that
    /// breakpoint once so the stopped instruction can execute.
    pub fn debugger_step(&mut self) -> Option<StopReason> {
        let address = self.cpu.regs.pc;
        if let Some(reason) = self.check_pc_breakpoint(address) {
            return Some(reason);
        }
        self.execute_debugger_instruction(address, false)
    }

    /// Creates a resumable run-until target without changing machine state.
    pub fn begin_run_until(&self, address: u16) -> DebuggerRun {
        DebuggerRun::until(address)
    }

    /// Creates a resumable step-over target for the instruction at the current PC.
    pub fn begin_step_over(&self) -> Result<DebuggerRun, DebuggerError> {
        let address = self.cpu.regs.pc;
        let instruction = disassemble(address, |byte_address| self.peek(byte_address))
            .ok_or(DebuggerError::UndecodableStepOver)?;
        let kind = match instruction.text.split_whitespace().next() {
            Some("CALL") => StepOverKind::Call,
            Some("RST") => StepOverKind::Return,
            Some("DJNZ") => StepOverKind::Djnz,
            _ => StepOverKind::Single,
        };
        Ok(DebuggerRun::step_over(
            address,
            address.wrapping_add(instruction.length as u16),
            self.cpu.regs.sp,
            kind,
        ))
    }

    /// Runs a resumable target for at most `max_steps` CPU steps, capped at
    /// [`MAX_DEBUGGER_BATCH_STEPS`] so the caller can service pause and edit requests.
    pub fn run_debugger_batch(
        &mut self,
        run: &mut DebuggerRun,
        max_steps: usize,
    ) -> DebuggerRunResult {
        let max_steps = max_steps.min(MAX_DEBUGGER_BATCH_STEPS);
        let mut steps_executed = 0;
        loop {
            let address = self.cpu.regs.pc;
            if let Some(reason) = self.check_pc_breakpoint(address) {
                return DebuggerRunResult::Stopped(reason);
            }
            if let Some(reason) = run.reached(address) {
                return DebuggerRunResult::Stopped(reason);
            }
            if steps_executed == max_steps {
                return DebuggerRunResult::BatchLimitReached { steps_executed };
            }

            let interrupt_accepted = self.will_accept_interrupt();
            let reason = self.execute_debugger_instruction(address, !run.is_single_step());
            run.record_step(
                address,
                self.cpu.regs.pc,
                self.cpu.regs.sp,
                interrupt_accepted,
            );
            steps_executed += 1;
            if let Some(reason) = reason {
                return DebuggerRunResult::Stopped(reason);
            }
        }
    }

    fn check_pc_breakpoint(&mut self, address: u16) -> Option<StopReason> {
        let Self {
            cpu,
            memory,
            debugger,
            ..
        } = self;
        debugger.pc_breakpoint_before(address, &cpu.regs, |address| memory.read(address))
    }

    fn execute_debugger_instruction(
        &mut self,
        address: u16,
        allow_tape_assist: bool,
    ) -> Option<StopReason> {
        let frame_tstate = self.frame_tstate();
        let allow_tape_assist = allow_tape_assist && self.original_48k_rom;
        let Self {
            cpu,
            keyboard,
            memory,
            tape,
            debugger,
            ula,
            tstates,
            key_request_pending,
            ..
        } = self;
        let access_hits = {
            let Debugger {
                watchpoints, trace, ..
            } = debugger;
            Self::execute_cpu_step(
                cpu,
                keyboard,
                memory,
                tape,
                ula,
                tstates,
                key_request_pending,
                frame_tstate,
                watchpoints,
                trace,
                allow_tape_assist,
            )
        };
        access_hits.into_iter().find_map(|hit| {
            debugger
                .watchpoint_matches(hit.id, &cpu.regs, |address| memory.read(address))
                .then_some(StopReason::Watchpoint {
                    breakpoint_id: hit.id,
                    kind: hit.kind,
                    address: hit.address,
                    value: hit.value,
                    instruction_address: address,
                })
        })
    }

    fn will_accept_interrupt(&self) -> bool {
        self.frame_tstate() < FRAME_INTERRUPT_TSTATES_48K
            && self.cpu.regs.iff1
            && !self.cpu.regs.ei_pending
    }

    fn decoded_disassembly_line(
        &self,
        address: u16,
        boundary_is_heuristic: bool,
    ) -> Option<DisassemblyLine> {
        let instruction = disassemble(address, |byte_address| self.peek(byte_address))?;
        let bytes = (0..instruction.length)
            .map(|offset| self.peek(address.wrapping_add(offset as u16)))
            .collect();
        Some(DisassemblyLine {
            address,
            bytes,
            text: instruction.text,
            is_pc: address == self.cpu.regs.pc,
            boundary_is_heuristic,
            is_instruction: true,
        })
    }

    fn preceding_disassembly_line(&self, end_address: u16) -> DisassemblyLine {
        for length in (1..=4).rev() {
            let address = end_address.wrapping_sub(length as u16);
            if let Some(line) = self.decoded_disassembly_line(address, true) {
                if line.bytes.len() == length {
                    return line;
                }
            }
        }
        self.data_disassembly_line(end_address.wrapping_sub(1), true)
    }

    fn data_disassembly_line(&self, address: u16, boundary_is_heuristic: bool) -> DisassemblyLine {
        let byte = self.peek(address);
        DisassemblyLine {
            address,
            bytes: vec![byte],
            text: format!("DB 0x{byte:02X}"),
            is_pc: address == self.cpu.regs.pc,
            boundary_is_heuristic,
            is_instruction: false,
        }
    }

    /// Runs a bounded batch toward the next frame boundary, preserving progress
    /// and frame-scheduled input when stopped or yielded.
    pub fn run_debugger_frame_batch(&mut self, max_steps: usize) -> DebuggerFrameResult {
        self.run_debugger_frame_batch_inner(None, max_steps)
    }

    /// Runs a bounded batch toward the next frame boundary and a resumable target.
    pub fn run_debugger_frame_batch_until(
        &mut self,
        run: &mut DebuggerRun,
        max_steps: usize,
    ) -> DebuggerFrameResult {
        self.run_debugger_frame_batch_inner(Some(run), max_steps)
    }

    fn run_debugger_frame_batch_inner(
        &mut self,
        mut run: Option<&mut DebuggerRun>,
        max_steps: usize,
    ) -> DebuggerFrameResult {
        self.begin_scheduled_frame();
        let target_tstate = self
            .active_frame_target
            .expect("begin_scheduled_frame always sets an active target");
        let max_steps = max_steps.min(MAX_DEBUGGER_BATCH_STEPS);
        let mut steps_executed = 0;
        loop {
            if self.tstates >= target_tstate {
                self.complete_scheduled_frame();
                return DebuggerFrameResult::FrameCompleted;
            }
            if steps_executed == max_steps {
                return DebuggerFrameResult::BatchLimitReached { steps_executed };
            }
            let address = self.cpu.regs.pc;
            if let Some(reason) = self.check_pc_breakpoint(address) {
                return DebuggerFrameResult::Stopped(reason);
            }
            if let Some(reason) = run.as_deref_mut().and_then(|run| run.reached(address)) {
                return DebuggerFrameResult::Stopped(reason);
            }
            let interrupt_accepted = self.will_accept_interrupt();
            let allow_tape_assist = run.as_ref().is_none_or(|run| !run.is_single_step());
            let reason = self.execute_debugger_instruction(address, allow_tape_assist);
            if let Some(run) = run.as_deref_mut() {
                run.record_step(
                    address,
                    self.cpu.regs.pc,
                    self.cpu.regs.sp,
                    interrupt_accepted,
                );
            }
            steps_executed += 1;
            if let Some(reason) = reason {
                return DebuggerFrameResult::Stopped(reason);
            }
        }
    }

    fn begin_scheduled_frame(&mut self) {
        if self.active_frame_target.is_some() {
            return;
        }
        if self
            .input_queue
            .apply_frame(self.frames_rendered, &mut self.keyboard)
        {
            self.key_request_pending = false;
        }
        while self.next_frame_tstate <= self.tstates {
            self.next_frame_tstate += u64::from(TSTATES_PER_FRAME_48K);
        }
        self.active_frame_target = Some(self.next_frame_tstate);
    }

    fn complete_scheduled_frame(&mut self) {
        let target_tstate = self
            .active_frame_target
            .take()
            .expect("complete_scheduled_frame requires an active target");
        self.ula.render_frame(
            &self.memory,
            target_tstate - u64::from(TSTATES_PER_FRAME_48K),
            target_tstate,
            self.frames_rendered,
        );
        self.frames_rendered += 1;
        self.next_frame_tstate = target_tstate + u64::from(TSTATES_PER_FRAME_48K);
    }

    /// Sets or releases a Spectrum key.
    pub fn key(&mut self, key: Key, pressed: bool) {
        self.keyboard.set_key(key, pressed);
        if pressed {
            self.key_request_pending = false;
        }
    }

    /// Returns whether the ROM is currently requesting keyboard input.
    pub fn key_request_pending(&self) -> bool {
        self.key_request_pending
    }

    /// Queues text for frame-based entry through the Spectrum keyboard.
    pub fn type_text(&mut self, text: &str) -> Result<(), InputError> {
        self.input_queue.enqueue_text(text, self.frames_rendered)
    }

    /// Sets the hold and gap durations for subsequently queued key chords.
    pub fn set_typing_timing(
        &mut self,
        hold_frames: u32,
        gap_frames: u32,
    ) -> Result<(), InputError> {
        self.input_queue.set_timing(hold_frames, gap_frames)
    }

    /// Executes one CPU instruction through the machine bus.
    ///
    /// Like debugger single stepping, this never uses instant tape assistance.
    pub fn step(&mut self) {
        self.execute_instruction(false);
    }

    fn execute_instruction(&mut self, allow_tape_assist: bool) {
        let frame_tstate = self.frame_tstate();
        let allow_tape_assist = allow_tape_assist && self.original_48k_rom;
        let Self {
            cpu,
            keyboard,
            memory,
            tape,
            ula,
            debugger,
            tstates,
            key_request_pending,
            ..
        } = self;
        let _ = Self::execute_cpu_step(
            cpu,
            keyboard,
            memory,
            tape,
            ula,
            tstates,
            key_request_pending,
            frame_tstate,
            &[],
            &mut debugger.trace,
            allow_tape_assist,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_cpu_step(
        cpu: &mut Cpu,
        keyboard: &Keyboard,
        memory: &mut Memory,
        tape: &mut Deck,
        ula: &mut Ula,
        tstates: &mut u64,
        key_request_pending: &mut bool,
        frame_tstate: u32,
        watchpoints: &[Watchpoint],
        trace: &mut TraceBuffer,
        allow_tape_assist: bool,
    ) -> Vec<AccessHit> {
        if cpu.regs.pc == ROM_KEY_INPUT_ADDRESS_48K && !keyboard.any_pressed() {
            *key_request_pending = true;
        }
        let int_data = (frame_tstate < FRAME_INTERRUPT_TSTATES_48K).then_some(0xFF);
        let trace_entry = trace.is_enabled().then(|| {
            let address = cpu.regs.pc;
            let interrupt_accepted = int_data.is_some() && cpu.regs.iff1 && !cpu.regs.ei_pending;
            let (bytes, bytes_truncated) = if cpu.regs.halted || interrupt_accepted {
                (Vec::new(), false)
            } else if let Some(instruction) =
                disassemble(address, |byte_address| memory.read(byte_address))
            {
                let byte_count = instruction.length.min(MAX_TRACE_INSTRUCTION_BYTES);
                let bytes = (0..byte_count)
                    .map(|offset| memory.read(address.wrapping_add(offset as u16)))
                    .collect();
                (bytes, instruction.length > byte_count)
            } else {
                (Vec::new(), false)
            };
            (address, bytes, bytes_truncated)
        });
        let mut access_hits = Vec::new();
        let mut bus = MachineBus {
            memory,
            tape,
            keyboard,
            ula,
            tstates,
            watchpoints,
            access_hits: &mut access_hits,
        };
        if allow_tape_assist
            && watchpoints.is_empty()
            && !trace.is_enabled()
            && !(int_data.is_some() && cpu.regs.iff1 && !cpu.regs.ei_pending)
            && assist_tape_load(&mut cpu.regs, &mut bus)
        {
            return access_hits;
        }
        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data,
                nmi: false,
            },
        );
        if let Some((address, bytes, bytes_truncated)) = trace_entry {
            trace.record(TraceEntry {
                address,
                bytes,
                bytes_truncated,
                registers: cpu.regs.clone(),
            });
        }
        access_hits
    }

    /// Runs through the next scheduled 48K frame boundary.
    ///
    /// The current instruction is allowed to finish if it crosses the boundary.
    /// Later frame targets remain aligned to the original 69,888-T-state cadence.
    pub fn run_frame(&mut self) {
        self.begin_scheduled_frame();
        let target_tstate = self
            .active_frame_target
            .expect("begin_scheduled_frame always sets an active target");
        while self.tstates < target_tstate {
            self.execute_instruction(true);
        }
        self.complete_scheduled_frame();
    }

    /// Returns the absolute number of T-states elapsed since machine creation.
    pub fn tstates(&self) -> u64 {
        self.tstates
    }

    /// Returns the current position within the 48K frame in T-states.
    pub fn frame_tstate(&self) -> u32 {
        (self.tstates % u64::from(TSTATES_PER_FRAME_48K)) as u32
    }

    /// Returns the most recently rendered frame.
    pub fn framebuffer(&self) -> &Framebuffer {
        self.ula.framebuffer()
    }

    /// Returns and clears the speaker transitions recorded since the previous call.
    pub fn take_speaker_events(&mut self) -> Vec<SpeakerEvent> {
        self.ula.take_speaker_events()
    }

    /// Returns the current MIC output level.
    pub fn mic_level(&self) -> bool {
        self.ula.mic_level()
    }

    /// Returns the current speaker output level.
    pub fn speaker_level(&self) -> bool {
        self.ula.speaker_level()
    }
}

fn original_48k_rom(rom: &[u8; ROM_SIZE]) -> bool {
    let fingerprint = rom.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3)
    });
    fingerprint == 0x0A92_7C36_965E_6E82
        && rom[0x0556..0x055A] == [0x14, 0x08, 0x15, 0xF3]
        && rom[0x056B..0x0571] == [0xC0, 0xCD, 0xE7, 0x05, 0x30, 0xFA]
        && rom[0x05DF..0x05E3] == [0x7C, 0xFE, 1, 0xC9]
}

fn assist_tape_load(regs: &mut Regs, bus: &mut MachineBus<'_>) -> bool {
    if regs.pc != 0x056B
        || regs.halted
        || regs.iff1
        || regs.iff2
        || regs.ei_pending
        || regs.af & u16::from(flag::Z) == 0
        || regs.af_ & u16::from(flag::Z) != 0
        || bus.keyboard.read_port(0x7FFE) & 1 == 0
        || !(0x4000..=0xFFFC).contains(&regs.sp)
        || bus.memory.read(regs.sp) != 0x3F
        || bus.memory.read(regs.sp + 1) != 0x05
    {
        return false;
    }
    let Some(block) = bus.tape.instant_block() else {
        return false;
    };
    let Some(end) = regs.ix.checked_add(regs.de) else {
        return false;
    };
    let load = regs.af_ & u16::from(flag::C) != 0;
    let count = usize::from(regs.de);
    if block.flag() != regs.af_.to_be_bytes()[0]
        || !block.checksum_valid()
        || block.payload().len() != count
        || regs.ix < 0x4000
        || (u32::from(regs.ix) < u32::from(regs.sp) + 4 && end > regs.sp)
        || (!load
            && block
                .payload()
                .iter()
                .enumerate()
                .any(|(offset, byte)| bus.memory.read(regs.ix + offset as u16) != *byte))
    {
        return false;
    }
    // Eligibility is read-only; only now may the transfer touch bus time or RAM.
    if load {
        let block_index = bus.tape.status().block_index;
        for offset in 0..regs.de {
            let value = bus.tape.blocks()[block_index].payload()[usize::from(offset)];
            let address = regs.ix + offset;
            bus.contend(address, 3);
            bus.write(address, value);
            bus.tick(3);
        }
    }
    regs.ix = end;
    regs.de = 0;
    regs.af = u16::from(flag::C);
    // Rejoin a real RET; the next boundary can still stop on its PC breakpoint.
    regs.pc = 0x05E2;
    bus.tape.finish_block();
    true
}

struct MachineBus<'a> {
    memory: &'a mut Memory,
    tape: &'a mut Deck,
    keyboard: &'a Keyboard,
    ula: &'a mut Ula,
    tstates: &'a mut u64,
    watchpoints: &'a [Watchpoint],
    access_hits: &'a mut Vec<AccessHit>,
}

impl MachineBus<'_> {
    fn record_access(&mut self, kind: AccessKind, address: u16, value: u8) {
        for watchpoint in self
            .watchpoints
            .iter()
            .filter(|watchpoint| watchpoint.kind == kind && watchpoint.address == address)
        {
            if self.access_hits.iter().all(|hit| hit.id != watchpoint.id) {
                self.access_hits.push(AccessHit {
                    id: watchpoint.id,
                    kind,
                    address,
                    value,
                });
            }
        }
    }
}

impl Bus for MachineBus<'_> {
    fn read(&mut self, address: u16) -> u8 {
        let value = self.memory.read(address);
        self.record_access(AccessKind::MemoryRead, address, value);
        value
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory.write(address, value);
        self.record_access(AccessKind::MemoryWrite, address, value);
    }

    fn port_in(&mut self, port: u16) -> u8 {
        let mut value = self.keyboard.read_port(port);
        if port & 1 == 0 {
            value = (value & !0x40) | if self.tape.ear() { 0x40 } else { 0 };
        }
        self.record_access(AccessKind::PortInput, port, value);
        value
    }

    fn port_out(&mut self, port: u16, value: u8) {
        self.ula.write_port(port, *self.tstates, value);
        self.record_access(AccessKind::PortOutput, port, value);
    }

    fn tick(&mut self, tstates: u32) {
        *self.tstates += u64::from(tstates);
        self.tape.advance(u64::from(tstates));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debugger::{AccessKind, DebuggerFrameResult, DebuggerRunResult, StopReason};
    use crate::keyboard::Key;
    use crate::{memory::MemoryError, z80::Regs};

    fn assist_candidate() -> Machine {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine
            .tape
            .set_mode(crate::tape::LoadMode::Instant)
            .unwrap();
        machine
            .tape
            .insert(spectacular_formats::tap::read(&[5, 0, 0xFF, 0x12, 0xA5, 0x5A, 0x12]).unwrap());
        machine.tape.play().unwrap();
        machine.cpu.regs = Regs {
            pc: 0x056B,
            sp: 0xFF00,
            ix: 0x9000,
            de: 3,
            af: u16::from(flag::Z),
            af_: 0xFF01,
            ..Regs::default()
        };
        machine.poke(0xFF00, 0x3F).unwrap();
        machine.poke(0xFF01, 0x05).unwrap();
        machine
    }

    fn try_assist(machine: &mut Machine) -> (bool, Vec<AccessHit>) {
        let mut hits = Vec::new();
        let assisted = assist_tape_load(
            &mut machine.cpu.regs,
            &mut MachineBus {
                memory: &mut machine.memory,
                tape: &mut machine.tape,
                keyboard: &machine.keyboard,
                ula: &mut machine.ula,
                tstates: &mut machine.tstates,
                watchpoints: &machine.debugger.watchpoints,
                access_hits: &mut hits,
            },
        );
        (assisted, hits)
    }

    #[test]
    fn instant_verify_performs_no_writes_even_of_identical_values() {
        let mut machine = assist_candidate();
        machine.cpu.regs.af_ = 0xFF00;
        for (offset, byte) in [0x12, 0xA5, 0x5A].into_iter().enumerate() {
            let address = 0x9000 + offset as u16;
            machine.poke(address, byte).unwrap();
            machine
                .add_watchpoint(AccessKind::MemoryWrite, address)
                .unwrap();
        }
        let memory = machine.memory.clone();
        let (assisted, hits) = try_assist(&mut machine);
        assert!(assisted);
        assert!(hits.is_empty());
        assert_eq!(machine.memory, memory);
        assert_eq!(machine.tstates(), 0);
    }

    #[test]
    fn declined_instant_eligibility_leaves_every_machine_field_unchanged() {
        for scenario in 0..18 {
            let mut machine = assist_candidate();
            match scenario {
                0 => machine.tape.stop(),
                1 => machine.cpu.regs.af_ = 0x0001,
                2 => {
                    machine.tape.insert(
                        spectacular_formats::tap::read(&[5, 0, 0xFF, 0x12, 0xA5, 0x5A, 0]).unwrap(),
                    );
                    machine.tape.play().unwrap();
                }
                3 => machine.cpu.regs.de = 2,
                4 => machine.tape.advance(3223 * 2168 + 667 + 735),
                5 => machine.cpu.regs.af_ = 0xFF00,
                6 => machine.cpu.regs.ix = 0x3FFF,
                7 => machine.cpu.regs.ix = 0xFFFE,
                8 => machine.cpu.regs.sp = 0x3FFF,
                9 => machine.cpu.regs.sp = 0xFFFF,
                10 => machine.poke(0xFF00, 0).unwrap(),
                11 => machine.cpu.regs.ix = 0xFF02,
                12 => machine.cpu.regs.af = 0,
                13 => machine.cpu.regs.af_ |= u16::from(flag::Z),
                14 => machine.cpu.regs.iff1 = true,
                15 => machine.cpu.regs.ei_pending = true,
                16 => machine.cpu.regs.halted = true,
                17 => machine.key(Key::Space, true),
                _ => unreachable!(),
            }
            let before = machine.clone();
            assert!(!try_assist(&mut machine).0, "scenario {scenario} assisted");
            assert!(machine == before, "scenario {scenario} mutated state");
        }
    }

    fn interrupt_ready_machine(tstates: u64) -> Machine {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.tstates = tstates;
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.sp = 0x9000;
        machine.cpu.regs.iff1 = true;
        machine.cpu.regs.iff2 = true;
        machine.cpu.regs.im = 1;
        machine
    }

    #[test]
    fn ram_program_executes_through_the_machine_bus() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        let program = [0x3E, 0x42, 0x32, 0xFF, 0xFF, 0x76];
        for (offset, byte) in program.into_iter().enumerate() {
            machine
                .memory
                .write(0x4000 + u16::try_from(offset).unwrap(), byte);
        }
        machine.cpu.regs.pc = 0x4000;

        machine.step();
        machine.step();
        machine.step();

        assert_eq!(machine.memory.read(0xFFFF), 0x42);
        assert_eq!(machine.cpu.regs.af.to_be_bytes()[0], 0x42);
        assert_eq!(machine.tstates(), 24);
    }

    fn read_keyboard_row(row_select: u8, pressed_keys: &[Key]) -> u8 {
        let mut machine = Machine::new([0; ROM_SIZE]);
        for &key in pressed_keys {
            machine.key(key, true);
        }
        let program = [
            0x3E, row_select, // LD A,row-select
            0xDB, 0xFE, // IN A,(0xFE)
            0x32, 0x00, 0x90, // LD (0x9000),A
        ];
        for (offset, byte) in program.into_iter().enumerate() {
            machine
                .memory
                .write(0x4000 + u16::try_from(offset).unwrap(), byte);
        }
        machine.cpu.regs.pc = 0x4000;

        machine.step();
        machine.step();
        machine.step();
        machine.memory.read(0x9000)
    }

    #[test]
    fn cpu_reads_the_selected_keyboard_half_rows_through_the_bus() {
        assert_eq!(read_keyboard_row(0xFD, &[Key::A]), 0xBE);
        assert_eq!(read_keyboard_row(0xFC, &[Key::A, Key::Q]), 0xBE);
        assert_eq!(read_keyboard_row(0xFD, &[]), 0xBF);
    }

    #[test]
    fn queued_text_updates_keyboard_state_at_frame_boundaries() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.type_text("A").unwrap();

        machine.run_frame();
        assert_eq!(machine.keyboard.read_port(0xFDFE), 0xFE);

        for _ in 1..3 {
            machine.run_frame();
            assert_eq!(machine.keyboard.read_port(0xFDFE), 0xFE);
        }
        machine.run_frame();
        assert_eq!(machine.keyboard.read_port(0xFDFE), 0xFF);
    }

    #[test]
    fn key_request_is_raised_at_rom_key_input_and_cleared_by_a_key_press() {
        let mut machine = Machine::new([0; ROM_SIZE]);

        machine.step();
        assert!(!machine.key_request_pending());

        machine.cpu.regs.pc = ROM_KEY_INPUT_ADDRESS_48K;
        machine.step();
        assert!(machine.key_request_pending());

        machine.key(Key::A, true);
        assert!(!machine.key_request_pending());
    }

    #[test]
    fn frame_interrupt_is_asserted_for_32_tstates() {
        let frame_length = u64::from(TSTATES_PER_FRAME_48K);
        for tstates in [0, 31, frame_length, frame_length + 31] {
            let mut machine = interrupt_ready_machine(tstates);

            machine.step();

            assert_eq!(machine.cpu.regs.pc, 0x0038);
        }

        let mut machine =
            interrupt_ready_machine(frame_length + u64::from(FRAME_INTERRUPT_TSTATES_48K));
        machine.step();

        assert_eq!(machine.cpu.regs.pc, 0x4001);
        assert_eq!(
            machine.tstates(),
            frame_length + u64::from(FRAME_INTERRUPT_TSTATES_48K) + 4
        );
    }

    #[test]
    fn run_frame_keeps_scheduled_boundaries_aligned_after_overshoot() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        for address in 0x4000..0x9000 {
            machine.memory.write(address, 0x34);
        }
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.hl = 0x9000;

        for frame in 1..=3 {
            machine.run_frame();

            let boundary = u64::from(TSTATES_PER_FRAME_48K) * frame;
            assert!(machine.tstates() >= boundary);
            assert!(machine.tstates() < boundary + 11);
            assert_eq!(
                machine.frame_tstate(),
                (machine.tstates() % u64::from(TSTATES_PER_FRAME_48K)) as u32
            );
        }
    }

    #[test]
    fn run_frame_publishes_the_rendered_machine_screen() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x80);
        machine.memory.write(0x5800, 1);

        machine.run_frame();

        assert_eq!(machine.framebuffer().pixel(48, 48), Some([0, 0, 0xD7]));
    }

    #[test]
    fn port_writes_update_ula_outputs_and_timestamp_speaker_edges() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        let program = [
            0x3E, 0x1B, // LD A,0x1B
            0xD3, 0xFE, // OUT (0xFE),A
            0x3E, 0x03, // LD A,0x03
            0xD3, 0xFC, // OUT (0xFC),A
            0x3E, 0x17, // LD A,0x17
            0xD3, 0xFF, // OUT (0xFF),A (not decoded by the ULA)
        ];
        for (offset, byte) in program.into_iter().enumerate() {
            machine
                .memory
                .write(0x4000 + u16::try_from(offset).unwrap(), byte);
        }
        machine.cpu.regs.pc = 0x4000;

        machine.step();
        machine.step();
        assert_eq!(machine.ula.border_color(), 3);
        assert!(machine.mic_level());
        assert!(machine.speaker_level());

        machine.step();
        machine.step();
        machine.step();
        machine.step();

        assert_eq!(machine.ula.border_color(), 3);
        assert!(!machine.mic_level());
        assert!(!machine.speaker_level());
        assert_eq!(
            machine.take_speaker_events(),
            [
                SpeakerEvent {
                    frame_tstate: 14,
                    level: true,
                },
                SpeakerEvent {
                    frame_tstate: 32,
                    level: false,
                },
            ]
        );
        assert!(machine.take_speaker_events().is_empty());
    }

    #[test]
    fn debugger_peek_and_ram_poke_do_not_advance_or_touch_other_machine_state() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0xA5);
        let before = machine.clone();

        assert_eq!(machine.peek(0x4000), 0xA5);
        assert_eq!(machine, before);

        machine.poke(0xFFFF, 0x5A).unwrap();

        let mut expected = before;
        expected.memory.write(0xFFFF, 0x5A);
        assert_eq!(machine, expected);
        assert_eq!(machine.peek(0xFFFF), 0x5A);
    }

    #[test]
    fn debugger_rejects_rom_writes_without_changing_machine_state() {
        let mut rom = [0; ROM_SIZE];
        rom[0x1234] = 0xA5;
        let mut machine = Machine::new(rom);
        let before = machine.clone();

        assert_eq!(
            machine.poke(0x1234, 0x5A),
            Err(MemoryError::WriteToRom { address: 0x1234 })
        );
        assert_eq!(machine, before);
        assert_eq!(machine.peek(0x1234), 0xA5);
    }

    #[test]
    fn debugger_registers_round_trip_complete_state() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        let regs = Regs {
            af: 0x1234,
            bc: 0x2345,
            de: 0x3456,
            hl: 0x4567,
            af_: 0x5678,
            bc_: 0x6789,
            de_: 0x789A,
            hl_: 0x89AB,
            ix: 0x9ABC,
            iy: 0xABCD,
            sp: 0xBCDE,
            pc: 0xCDEF,
            i: 0xDE,
            r: 0xEF,
            p: true,
            wz: 0xFEDC,
            iff1: true,
            iff2: true,
            im: 2,
            halted: true,
            q: 0xA5,
            ei_pending: true,
        };

        machine.set_regs(&regs).unwrap();

        assert_eq!(machine.regs(), regs);
    }

    #[test]
    fn debugger_rejects_invalid_interrupt_mode_without_partial_register_update() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        let before = machine.regs();
        let invalid = Regs {
            im: 3,
            ..Regs::default()
        };

        assert_eq!(
            machine.set_regs(&invalid),
            Err(RegisterError::InvalidInterruptMode(3))
        );
        assert_eq!(machine.regs(), before);
    }

    #[test]
    fn debugger_pc_breakpoint_stops_before_execution_and_resume_skips_it_once() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x3E);
        machine.memory.write(0x4001, 0x42);
        machine.cpu.regs.pc = 0x4000;
        let breakpoint_id = machine.add_pc_breakpoint(0x4000).unwrap();

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::ProgramCounterBreakpoint {
                breakpoint_id,
                address: 0x4000,
            })
        );
        assert_eq!(machine.regs().pc, 0x4000);
        assert_eq!(machine.tstates(), 0);

        assert_eq!(machine.debugger_step(), None);
        assert_eq!(machine.regs().pc, 0x4002);
        assert_eq!(machine.regs().af.to_be_bytes()[0], 0x42);
        assert_eq!(machine.tstates(), 7);
    }

    #[test]
    fn debugger_memory_watchpoint_reports_first_cpu_write_after_instruction() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x22);
        machine.memory.write(0x4001, 0x00);
        machine.memory.write(0x4002, 0x50);
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.hl = 0x1234;
        let first = machine
            .add_watchpoint(AccessKind::MemoryWrite, 0x5000)
            .unwrap();
        machine
            .add_watchpoint(AccessKind::MemoryWrite, 0x5001)
            .unwrap();

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id: first,
                kind: AccessKind::MemoryWrite,
                address: 0x5000,
                value: 0x34,
                instruction_address: 0x4000,
            })
        );
        assert_eq!(machine.peek(0x5000), 0x34);
        assert_eq!(machine.peek(0x5001), 0x12);
        assert_eq!(machine.tstates(), 16);
    }

    #[test]
    fn debugger_memory_read_watchpoint_observes_cpu_fetch_but_not_debugger_peek() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x00);
        machine.cpu.regs.pc = 0x4000;
        let breakpoint_id = machine
            .add_watchpoint(AccessKind::MemoryRead, 0x4000)
            .unwrap();

        assert_eq!(machine.peek(0x4000), 0x00);
        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id,
                kind: AccessKind::MemoryRead,
                address: 0x4000,
                value: 0x00,
                instruction_address: 0x4000,
            })
        );
        assert_eq!(machine.regs().pc, 0x4001);
        assert_eq!(machine.tstates(), 4);
    }

    #[test]
    fn debugger_port_watchpoints_report_input_and_output_accesses() {
        let mut input_machine = Machine::new([0; ROM_SIZE]);
        input_machine.memory.write(0x4000, 0xED);
        input_machine.memory.write(0x4001, 0x78);
        input_machine.cpu.regs.pc = 0x4000;
        input_machine.cpu.regs.bc = 0x00FE;
        let input_id = input_machine
            .add_watchpoint(AccessKind::PortInput, 0x00FE)
            .unwrap();

        assert_eq!(
            input_machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id: input_id,
                kind: AccessKind::PortInput,
                address: 0x00FE,
                value: 0xBF,
                instruction_address: 0x4000,
            })
        );

        let mut output_machine = Machine::new([0; ROM_SIZE]);
        output_machine.memory.write(0x4000, 0xED);
        output_machine.memory.write(0x4001, 0x79);
        output_machine.cpu.regs.pc = 0x4000;
        output_machine.cpu.regs.bc = 0x00FE;
        output_machine.cpu.regs.af = 0x1200;
        let output_id = output_machine
            .add_watchpoint(AccessKind::PortOutput, 0x00FE)
            .unwrap();

        assert_eq!(
            output_machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id: output_id,
                kind: AccessKind::PortOutput,
                address: 0x00FE,
                value: 0x12,
                instruction_address: 0x4000,
            })
        );
    }

    #[test]
    fn debugger_resume_checks_other_stops_and_debugger_edits_do_not_hit_watchpoints() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0xED);
        machine.memory.write(0x4001, 0x79);
        machine.memory.write(0x4002, 0x00);
        machine.memory.write(0x4003, 0x00);
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.bc = 0x00FE;
        machine.cpu.regs.af = 0x1200;
        let pc_id = machine.add_pc_breakpoint(0x4000).unwrap();
        let port_id = machine
            .add_watchpoint(AccessKind::PortOutput, 0x00FE)
            .unwrap();
        machine
            .add_watchpoint(AccessKind::MemoryWrite, 0x5000)
            .unwrap();

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::ProgramCounterBreakpoint {
                breakpoint_id: pc_id,
                address: 0x4000,
            })
        );
        machine.poke(0x5000, 0xA5).unwrap();
        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id: port_id,
                kind: AccessKind::PortOutput,
                address: 0x00FE,
                value: 0x12,
                instruction_address: 0x4000,
            })
        );
        assert_eq!(machine.peek(0x5000), 0xA5);
        assert_eq!(machine.regs().pc, 0x4002);
    }

    #[test]
    fn conditional_pc_breakpoints_evaluate_before_the_instruction() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x3C);
        machine.memory.write(0x4001, 0xC3);
        machine.memory.write(0x4002, 0x00);
        machine.memory.write(0x4003, 0x40);
        machine.cpu.regs.pc = 0x4000;
        let breakpoint_id = machine
            .add_conditional_pc_breakpoint(0x4000, "A == 1")
            .unwrap();

        assert_eq!(machine.debugger_step(), None);
        assert_eq!(machine.regs().af.to_be_bytes()[0], 1);
        assert_eq!(machine.regs().pc, 0x4001);

        assert_eq!(machine.debugger_step(), None);
        assert_eq!(machine.regs().pc, 0x4000);

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::ProgramCounterBreakpoint {
                breakpoint_id,
                address: 0x4000,
            })
        );
        assert_eq!(machine.regs().af.to_be_bytes()[0], 1);
        assert_eq!(machine.regs().pc, 0x4000);
    }

    #[test]
    fn conditional_watchpoints_evaluate_after_the_instruction() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x77);
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.hl = 0x5000;
        machine.cpu.regs.af = 0x0100;
        let breakpoint_id = machine
            .add_conditional_watchpoint(AccessKind::MemoryWrite, 0x5000, "[0x5000] == 1")
            .unwrap();

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id,
                kind: AccessKind::MemoryWrite,
                address: 0x5000,
                value: 1,
                instruction_address: 0x4000,
            })
        );
        assert_eq!(machine.peek(0x5000), 1);
        assert_eq!(machine.tstates(), 7);
    }

    #[test]
    fn false_conditional_watchpoint_does_not_hide_later_accesses() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x22);
        machine.memory.write(0x4001, 0x00);
        machine.memory.write(0x4002, 0x50);
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.hl = 0x1234;
        machine
            .add_conditional_watchpoint(AccessKind::MemoryWrite, 0x5000, "A == 1")
            .unwrap();
        let second = machine
            .add_watchpoint(AccessKind::MemoryWrite, 0x5001)
            .unwrap();

        assert_eq!(
            machine.debugger_step(),
            Some(StopReason::Watchpoint {
                breakpoint_id: second,
                kind: AccessKind::MemoryWrite,
                address: 0x5001,
                value: 0x12,
                instruction_address: 0x4000,
            })
        );
    }

    #[test]
    fn invalid_conditional_breakpoint_is_not_partially_installed() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x00);
        machine.cpu.regs.pc = 0x4000;

        assert!(machine
            .add_conditional_pc_breakpoint(0x4000, "A ==")
            .is_err());
        assert_eq!(machine.debugger_step(), None);
        assert_eq!(machine.regs().pc, 0x4001);
        assert_eq!(machine.tstates(), 4);
    }

    #[test]
    fn run_until_resumes_after_a_bounded_batch_and_wraps_pc() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0xFFFF, 0x00);
        machine.cpu.regs.pc = 0xFFFF;
        let mut run = machine.begin_run_until(0x0000);

        assert_eq!(
            machine.run_debugger_batch(&mut run, 1),
            DebuggerRunResult::Stopped(StopReason::RunUntilReached { address: 0x0000 })
        );
        assert_eq!(machine.regs().pc, 0x0000);

        let mut step_over = Machine::new([0; ROM_SIZE]);
        step_over.memory.write(0xFFFF, 0x00);
        step_over.cpu.regs.pc = 0xFFFF;
        let mut step_over_run = step_over.begin_step_over().unwrap();
        assert_eq!(
            step_over.run_debugger_batch(&mut step_over_run, 1),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x0000 })
        );
    }

    #[test]
    fn run_until_yields_and_resumes_without_losing_its_target() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        for address in 0x4000..0x4004 {
            machine.memory.write(address, 0x00);
        }
        machine.cpu.regs.pc = 0x4000;
        let mut run = machine.begin_run_until(0x4003);

        assert_eq!(
            machine.run_debugger_batch(&mut run, 2),
            DebuggerRunResult::BatchLimitReached { steps_executed: 2 }
        );
        assert_eq!(machine.regs().pc, 0x4002);
        assert_eq!(
            machine.run_debugger_batch(&mut run, 2),
            DebuggerRunResult::Stopped(StopReason::RunUntilReached { address: 0x4003 })
        );
        assert_eq!(machine.regs().pc, 0x4003);
    }

    #[test]
    fn debugger_batches_apply_a_fixed_step_ceiling() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.cpu.regs.pc = 0x4000;
        let mut run = machine.begin_run_until(0x5000);

        assert_eq!(
            machine.run_debugger_batch(&mut run, usize::MAX),
            DebuggerRunResult::BatchLimitReached {
                steps_executed: MAX_DEBUGGER_BATCH_STEPS,
            }
        );
        assert_eq!(
            machine.regs().pc,
            0x4000u16.wrapping_add(MAX_DEBUGGER_BATCH_STEPS as u16)
        );
    }

    #[test]
    fn run_until_stops_for_breakpoints_and_can_resume_to_its_target() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        for address in 0x4000..0x4004 {
            machine.memory.write(address, 0x00);
        }
        machine.cpu.regs.pc = 0x4000;
        let breakpoint_id = machine.add_pc_breakpoint(0x4001).unwrap();
        let mut run = machine.begin_run_until(0x4003);

        assert_eq!(
            machine.run_debugger_batch(&mut run, 8),
            DebuggerRunResult::Stopped(StopReason::ProgramCounterBreakpoint {
                breakpoint_id,
                address: 0x4001,
            })
        );
        assert_eq!(
            machine.run_debugger_batch(&mut run, 8),
            DebuggerRunResult::Stopped(StopReason::RunUntilReached { address: 0x4003 })
        );
        assert_eq!(machine.regs().pc, 0x4003);
    }

    #[test]
    fn step_over_runs_nested_calls_and_stops_at_the_return_address() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0xCD);
        machine.memory.write(0x4001, 0x00);
        machine.memory.write(0x4002, 0x41);
        machine.memory.write(0x4100, 0xCD);
        machine.memory.write(0x4101, 0x00);
        machine.memory.write(0x4102, 0x42);
        machine.memory.write(0x4103, 0xC9);
        machine.memory.write(0x4200, 0xC9);
        machine.cpu.regs.pc = 0x4000;
        machine.cpu.regs.sp = 0x8000;
        let mut run = machine.begin_step_over().unwrap();

        assert_eq!(
            machine.run_debugger_batch(&mut run, 16),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4003 })
        );
        assert_eq!(machine.regs().pc, 0x4003);
        assert_eq!(machine.regs().sp, 0x8000);
    }

    #[test]
    fn step_over_handles_untaken_call_and_taken_djnz() {
        let mut call = Machine::new([0; ROM_SIZE]);
        call.memory.write(0x4000, 0xC4);
        call.memory.write(0x4001, 0x00);
        call.memory.write(0x4002, 0x41);
        call.cpu.regs.pc = 0x4000;
        call.cpu.regs.sp = 0x8000;
        call.cpu.regs.af = 0x0040;
        let mut call_run = call.begin_step_over().unwrap();
        assert_eq!(
            call.run_debugger_batch(&mut call_run, 4),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4003 })
        );
        assert_eq!(call.regs().sp, 0x8000);
        assert_eq!(call.regs().pc, 0x4003);

        let mut djnz = Machine::new([0; ROM_SIZE]);
        djnz.memory.write(0x4000, 0x10);
        djnz.memory.write(0x4001, 0xFE);
        djnz.cpu.regs.pc = 0x4000;
        djnz.cpu.regs.bc = 0x0200;
        let mut djnz_run = djnz.begin_step_over().unwrap();
        assert_eq!(
            djnz.run_debugger_batch(&mut djnz_run, 4),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4002 })
        );
        assert_eq!(djnz.regs().pc, 0x4002);
        assert_eq!(djnz.regs().bc >> 8, 0);

        let mut untaken_djnz = Machine::new([0; ROM_SIZE]);
        untaken_djnz.memory.write(0x4000, 0x10);
        untaken_djnz.memory.write(0x4001, 0xFE);
        untaken_djnz.cpu.regs.pc = 0x4000;
        untaken_djnz.cpu.regs.bc = 0x0100;
        let mut untaken_run = untaken_djnz.begin_step_over().unwrap();
        assert_eq!(
            untaken_djnz.run_debugger_batch(&mut untaken_run, 4),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4002 })
        );
        assert_eq!(untaken_djnz.regs().pc, 0x4002);
        assert_eq!(untaken_djnz.regs().bc >> 8, 0);
    }

    #[test]
    fn step_over_handles_rst_and_interrupts() {
        let mut rom = [0; ROM_SIZE];
        rom[8] = 0xC9;
        let mut rst = Machine::new(rom);
        rst.memory.write(0x4000, 0xCF);
        rst.cpu.regs.pc = 0x4000;
        rst.cpu.regs.sp = 0x8000;
        let mut rst_run = rst.begin_step_over().unwrap();
        assert_eq!(
            rst.run_debugger_batch(&mut rst_run, 8),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4001 })
        );
        assert_eq!(rst.regs().pc, 0x4001);

        let mut rom = [0; ROM_SIZE];
        rom[0x38] = 0xC9;
        let mut interrupted = Machine::new(rom);
        interrupted.memory.write(0x4000, 0xCD);
        interrupted.memory.write(0x4001, 0x00);
        interrupted.memory.write(0x4002, 0x41);
        interrupted.memory.write(0x4100, 0xC9);
        interrupted.cpu.regs.pc = 0x4000;
        interrupted.cpu.regs.sp = 0x8000;
        interrupted.cpu.regs.im = 1;
        interrupted.cpu.regs.iff1 = true;
        interrupted.cpu.regs.iff2 = true;
        let mut interrupted_run = interrupted.begin_step_over().unwrap();
        assert_eq!(
            interrupted.run_debugger_batch(&mut interrupted_run, 16),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4003 })
        );
        assert_eq!(interrupted.regs().pc, 0x4003);
        assert_eq!(interrupted.regs().sp, 0x8000);
    }

    #[test]
    fn step_over_halt_is_bounded_and_completes_after_one_halt_cycle() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x76);
        machine.cpu.regs.pc = 0x4000;
        let mut run = machine.begin_step_over().unwrap();

        assert_eq!(
            machine.run_debugger_batch(&mut run, 1),
            DebuggerRunResult::Stopped(StopReason::StepOverComplete { address: 0x4001 })
        );
        assert!(machine.regs().halted);
        assert_eq!(machine.tstates(), 4);

        let mut halted = Machine::new([0; ROM_SIZE]);
        halted.memory.write(0x4000, 0x76);
        halted.cpu.regs.pc = 0x4000;
        let mut run_until = halted.begin_run_until(0x4100);
        assert_eq!(
            halted.run_debugger_batch(&mut run_until, 2),
            DebuggerRunResult::BatchLimitReached { steps_executed: 2 }
        );
        assert!(halted.regs().halted);
    }

    #[test]
    fn interrupted_frame_resumes_with_matching_timing_input_and_interrupts() {
        let rom = [0; ROM_SIZE];
        let mut uninterrupted = Machine::new(rom);
        uninterrupted.cpu.regs.pc = 0x4000;
        uninterrupted.cpu.regs.sp = 0x8000;
        uninterrupted.cpu.regs.iff1 = true;
        uninterrupted.cpu.regs.iff2 = true;
        uninterrupted.type_text("A").unwrap();

        let mut resumed = Machine::new(rom);
        resumed.cpu.regs.pc = 0x4000;
        resumed.cpu.regs.sp = 0x8000;
        resumed.cpu.regs.iff1 = true;
        resumed.cpu.regs.iff2 = true;
        resumed.type_text("A").unwrap();
        let breakpoint_id = resumed.add_pc_breakpoint(0x0038).unwrap();

        assert_eq!(
            resumed.run_debugger_frame_batch(1),
            DebuggerFrameResult::BatchLimitReached { steps_executed: 1 }
        );
        assert_eq!(
            resumed.run_debugger_frame_batch(8),
            DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
                breakpoint_id,
                address: 0x0038,
            })
        );
        assert!(resumed.remove_breakpoint(breakpoint_id));

        let mut continued_by_run_frame = resumed.clone();
        continued_by_run_frame.run_frame();
        uninterrupted.run_frame();

        let mut frame_completed = false;
        for _ in 0..100 {
            match resumed.run_debugger_frame_batch(MAX_DEBUGGER_BATCH_STEPS) {
                DebuggerFrameResult::FrameCompleted => {
                    frame_completed = true;
                    break;
                }
                DebuggerFrameResult::BatchLimitReached { .. } => {}
                DebuggerFrameResult::Stopped(reason) => {
                    panic!("unexpected debugger stop while resuming frame: {reason:?}")
                }
            }
        }
        assert!(frame_completed);

        for machine in [&resumed, &continued_by_run_frame] {
            assert_eq!(machine.regs(), uninterrupted.regs());
            assert_eq!(machine.tstates(), uninterrupted.tstates());
            assert_eq!(machine.framebuffer(), uninterrupted.framebuffer());
            assert_eq!(machine.keyboard, uninterrupted.keyboard);
            assert_eq!(machine.input_queue, uninterrupted.input_queue);
            assert_eq!(machine.frames_rendered, uninterrupted.frames_rendered);
            assert_eq!(machine.next_frame_tstate, uninterrupted.next_frame_tstate);
        }
    }

    #[test]
    fn trace_is_bounded_and_returns_the_newest_entries_in_order() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x3E);
        machine.memory.write(0x4001, 0x42);
        machine.memory.write(0x4002, 0x3C);
        machine.memory.write(0x4003, 0x00);
        machine.cpu.regs.pc = 0x4000;
        assert!(machine.trace_entries().is_empty());
        machine.set_trace_capacity(Some(2)).unwrap();

        assert_eq!(machine.debugger_step(), None);
        machine.step();
        assert_eq!(machine.debugger_step(), None);

        let trace = machine.trace_entries();
        assert_eq!(
            trace.iter().map(|entry| entry.address).collect::<Vec<_>>(),
            [0x4002, 0x4003]
        );
        assert_eq!(trace[0].bytes, [0x3C]);
        assert!(!trace[0].bytes_truncated);
        assert_eq!(trace[0].registers.af >> 8, 0x43);
        assert_eq!(trace[0].registers.pc, 0x4003);
        assert_eq!(trace[1].bytes, [0x00]);
        assert_eq!(trace[1].registers.af >> 8, 0x43);
        assert_eq!(trace[1].registers.pc, 0x4004);
        assert_eq!(
            machine.set_trace_capacity(Some(0)),
            Err(DebuggerError::InvalidTraceCapacity(0))
        );
        assert_eq!(machine.trace_entries().len(), 2);
        machine.set_trace_capacity(None).unwrap();
        assert!(machine.trace_entries().is_empty());

        let mut long_instruction = Machine::new([0; ROM_SIZE]);
        for offset in 0..MAX_TRACE_INSTRUCTION_BYTES {
            long_instruction.memory.write(0x4100 + offset as u16, 0xDD);
        }
        long_instruction
            .memory
            .write(0x4100 + MAX_TRACE_INSTRUCTION_BYTES as u16, 0x00);
        long_instruction.cpu.regs.pc = 0x4100;
        long_instruction.set_trace_capacity(Some(1)).unwrap();
        assert_eq!(long_instruction.debugger_step(), None);
        let trace = long_instruction.trace_entries();
        assert_eq!(trace[0].bytes.len(), MAX_TRACE_INSTRUCTION_BYTES);
        assert!(trace[0].bytes_truncated);
    }

    #[test]
    fn disassembly_uses_safe_memory_reads_and_marks_heuristic_boundaries() {
        let mut machine = Machine::new([0; ROM_SIZE]);
        machine.memory.write(0x4000, 0x3E);
        machine.memory.write(0x4001, 0x42);
        machine.memory.write(0x4002, 0x21);
        machine.memory.write(0x4003, 0x34);
        machine.memory.write(0x4004, 0x12);
        machine.cpu.regs.pc = 0x4002;

        let lines = machine.disassemble_around(0x4002, 1, 1).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].address, 0x4000);
        assert_eq!(lines[0].text, "LD A, 0x42");
        assert!(lines[0].boundary_is_heuristic);
        assert_eq!(lines[1].address, 0x4002);
        assert_eq!(lines[1].bytes, [0x21, 0x34, 0x12]);
        assert_eq!(lines[1].text, "LD HL, 0x1234");
        assert!(lines[1].is_pc);
        assert_eq!(lines[2].address, 0x4005);
        assert_eq!(lines[2].text, "NOP");
        assert_eq!(machine.tstates(), 0);
    }

    #[test]
    fn all_prefix_memory_returns_a_disassembly_error_without_time_advancing() {
        let mut machine = Machine::new([0xDD; ROM_SIZE]);
        for address in 0x4000..=u16::MAX {
            machine.memory.write(address, 0xDD);
        }
        machine.cpu.regs.pc = 0x4000;

        assert_eq!(
            machine.disassemble_at(0x4000),
            Err(DebuggerError::UndecodableInstruction { address: 0x4000 })
        );
        assert_eq!(
            machine.disassemble_around(0x4000, 1, 1),
            Err(DebuggerError::UndecodableInstruction { address: 0x4000 })
        );
        assert_eq!(
            machine.begin_step_over(),
            Err(DebuggerError::UndecodableStepOver)
        );
        assert_eq!(machine.regs().pc, 0x4000);
        assert_eq!(machine.tstates(), 0);
    }
}
