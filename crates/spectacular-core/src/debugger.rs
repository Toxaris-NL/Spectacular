use crate::{
    condition::{Condition, ConditionError},
    z80::Regs,
};
use std::{collections::VecDeque, error::Error, fmt, num::NonZeroU64};

/// Maximum number of instruction records retained by the trace ring.
pub const MAX_TRACE_CAPACITY: usize = 1024;
/// Maximum encoded bytes stored per trace entry; longer instructions are marked truncated.
pub const MAX_TRACE_INSTRUCTION_BYTES: usize = 16;
/// Maximum number of lines returned by one around-PC disassembly request.
pub const MAX_DISASSEMBLY_LINES: usize = 64;

/// One executed CPU step retained by the debugger trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceEntry {
    /// Program counter sampled before the CPU step.
    pub address: u16,
    /// Encoded instruction bytes, or empty for an interrupt or HALT cycle.
    pub bytes: Vec<u8>,
    /// Whether more than [`MAX_TRACE_INSTRUCTION_BYTES`] bytes were decoded.
    pub bytes_truncated: bool,
    /// Register state after the CPU step.
    pub registers: Regs,
}

/// One disassembly row with explicit address, bytes, and boundary confidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisassemblyLine {
    /// Address at which this row begins.
    pub address: u16,
    /// Encoded bytes represented by this row.
    pub bytes: Vec<u8>,
    /// Existing Z80 disassembler text or a data-byte placeholder.
    pub text: String,
    /// Whether this row begins at the machine's current PC.
    pub is_pc: bool,
    /// Whether this row was inferred by backward decoding rather than anchored.
    pub boundary_is_heuristic: bool,
    /// False for fallback data-byte placeholders.
    pub is_instruction: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TraceBuffer {
    capacity: Option<usize>,
    entries: VecDeque<TraceEntry>,
}

impl TraceBuffer {
    pub(crate) fn set_capacity(&mut self, capacity: Option<usize>) -> Result<(), DebuggerError> {
        if let Some(capacity) = capacity {
            if capacity == 0 || capacity > MAX_TRACE_CAPACITY {
                return Err(DebuggerError::InvalidTraceCapacity(capacity));
            }
        }
        self.capacity = capacity;
        self.entries.clear();
        Ok(())
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.capacity.is_some()
    }

    pub(crate) fn record(&mut self, entry: TraceEntry) {
        let Some(capacity) = self.capacity else {
            return;
        };
        if self.entries.len() == capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub(crate) fn entries(&self) -> Vec<TraceEntry> {
        self.entries.iter().cloned().collect()
    }
}

/// Unique identifier for a debugger breakpoint or watchpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BreakpointId(NonZeroU64);

impl BreakpointId {
    /// Returns the numeric identifier.
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// A CPU bus access observed by a watchpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    /// A CPU memory read, including instruction fetches.
    MemoryRead,
    /// A CPU memory write.
    MemoryWrite,
    /// A CPU port input.
    PortInput,
    /// A CPU port output.
    PortOutput,
}

/// The kind of an installed breakpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakpointKind {
    /// Stops before executing an instruction at the address.
    ProgramCounter,
    /// Stops after an instruction accesses the specified memory address or port.
    Watchpoint(AccessKind),
}

/// An installed breakpoint or watchpoint, including its original condition text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreakpointInfo {
    /// Stable identifier used to remove this breakpoint.
    pub id: BreakpointId,
    /// The kind of stop to observe.
    pub kind: BreakpointKind,
    /// Instruction address, memory address, or port number.
    pub address: u16,
    /// Original condition text, if conditional.
    pub condition: Option<String>,
}

/// Why debugger-controlled execution stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// Execution reached a PC breakpoint before fetching its instruction.
    ProgramCounterBreakpoint {
        /// The breakpoint that stopped execution.
        breakpoint_id: BreakpointId,
        /// The address where execution stopped.
        address: u16,
    },
    /// A watched CPU bus access occurred during the completed instruction.
    Watchpoint {
        /// The watchpoint that matched the access.
        breakpoint_id: BreakpointId,
        /// The kind of bus access.
        kind: AccessKind,
        /// Memory address or port number accessed.
        address: u16,
        /// Byte read or written by the CPU.
        value: u8,
        /// Address of the instruction that performed the access.
        instruction_address: u16,
    },
    /// A run-until operation reached its target address.
    RunUntilReached {
        /// The address reached before its instruction was executed.
        address: u16,
    },
    /// A step-over operation returned to the instruction after the stepped instruction.
    StepOverComplete {
        /// The return address reached before its instruction was executed.
        address: u16,
    },
    /// Execution was paused at an instruction boundary.
    Paused {
        /// Program counter where execution was paused.
        address: u16,
    },
}

/// Maximum CPU steps executed by one debugger batch before yielding to its caller.
pub const MAX_DEBUGGER_BATCH_STEPS: usize = 256;

/// Persistent target state for resumable debugger execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebuggerRun {
    instruction_address: u16,
    address: u16,
    kind: RunKind,
    initial_sp: u16,
    first_step_pending: bool,
    completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunKind {
    Until,
    StepOver(StepOverKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepOverKind {
    Single,
    Call,
    Return,
    Djnz,
}

impl DebuggerRun {
    pub(crate) fn is_single_step(&self) -> bool {
        self.kind == RunKind::StepOver(StepOverKind::Single)
    }

    pub(crate) fn until(address: u16) -> Self {
        Self {
            instruction_address: address,
            address,
            kind: RunKind::Until,
            initial_sp: 0,
            first_step_pending: false,
            completed: false,
        }
    }

    pub(crate) fn step_over(
        instruction_address: u16,
        address: u16,
        initial_sp: u16,
        kind: StepOverKind,
    ) -> Self {
        Self {
            instruction_address,
            address,
            kind: RunKind::StepOver(kind),
            initial_sp,
            first_step_pending: true,
            completed: false,
        }
    }

    pub(crate) fn reached(&mut self, pc: u16) -> Option<StopReason> {
        if self.completed || (!self.first_step_pending && pc == self.address) {
            self.completed = true;
            return Some(match self.kind {
                RunKind::Until => StopReason::RunUntilReached {
                    address: self.address,
                },
                RunKind::StepOver(_) => StopReason::StepOverComplete {
                    address: self.address,
                },
            });
        }
        None
    }

    pub(crate) fn record_step(
        &mut self,
        instruction_address: u16,
        pc: u16,
        sp: u16,
        interrupt_accepted: bool,
    ) {
        let RunKind::StepOver(kind) = self.kind else {
            return;
        };
        if !self.first_step_pending {
            return;
        }
        if instruction_address != self.instruction_address {
            return;
        }
        if interrupt_accepted {
            if kind == StepOverKind::Single {
                self.completed = true;
            }
            return;
        }

        self.first_step_pending = false;
        match kind {
            StepOverKind::Single => self.completed = true,
            StepOverKind::Call if sp == self.initial_sp => self.completed = true,
            StepOverKind::Djnz if pc == self.address => self.completed = true,
            StepOverKind::Call | StepOverKind::Return | StepOverKind::Djnz => {}
        }
    }
}

/// Result of executing one bounded debugger batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebuggerRunResult {
    /// A breakpoint, watchpoint, or run target stopped execution.
    Stopped(StopReason),
    /// The batch reached its step limit and may be resumed with the same target.
    BatchLimitReached {
        /// Number of CPU steps executed in the batch.
        steps_executed: usize,
    },
}

/// Result of a bounded debugger batch targeting the next video-frame boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebuggerFrameResult {
    /// The scheduled frame completed and its framebuffer was rendered.
    FrameCompleted,
    /// A breakpoint or watchpoint stopped execution before the frame completed.
    Stopped(StopReason),
    /// The batch reached its step limit and may be resumed without rescheduling input.
    BatchLimitReached {
        /// Number of CPU steps executed in the batch.
        steps_executed: usize,
    },
}

/// An error configuring or starting a debugger operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebuggerError {
    /// The finite breakpoint identifier space has been exhausted.
    BreakpointIdExhausted,
    /// The condition expression is invalid.
    InvalidCondition(ConditionError),
    /// Step-over cannot decode an instruction at the current PC.
    UndecodableStepOver,
    /// The requested trace capacity is outside the supported range.
    InvalidTraceCapacity(usize),
    /// An around-PC disassembly request exceeds the bounded line count.
    TooManyDisassemblyLines(usize),
    /// No complete instruction can be decoded at the requested address.
    UndecodableInstruction {
        /// Address at which decoding failed.
        address: u16,
    },
}

impl fmt::Display for DebuggerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BreakpointIdExhausted => {
                formatter.write_str("debugger breakpoint identifier space exhausted")
            }
            Self::InvalidCondition(error) => write!(formatter, "invalid condition: {error}"),
            Self::UndecodableStepOver => {
                formatter.write_str("cannot step over an instruction made only of prefixes")
            }
            Self::InvalidTraceCapacity(capacity) => write!(
                formatter,
                "trace capacity {capacity} is outside 1..={MAX_TRACE_CAPACITY}"
            ),
            Self::TooManyDisassemblyLines(lines) => write!(
                formatter,
                "disassembly request for {lines} lines exceeds the {MAX_DISASSEMBLY_LINES}-line limit"
            ),
            Self::UndecodableInstruction { address } => write!(
                formatter,
                "cannot decode an instruction at address 0x{address:04X}"
            ),
        }
    }
}

impl Error for DebuggerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidCondition(error) => Some(error),
            Self::BreakpointIdExhausted
            | Self::UndecodableStepOver
            | Self::InvalidTraceCapacity(_)
            | Self::TooManyDisassemblyLines(_)
            | Self::UndecodableInstruction { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PcBreakpoint {
    pub(crate) id: BreakpointId,
    pub(crate) address: u16,
    condition: Option<Condition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Watchpoint {
    pub(crate) id: BreakpointId,
    pub(crate) kind: AccessKind,
    pub(crate) address: u16,
    condition: Option<Condition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessHit {
    pub(crate) id: BreakpointId,
    pub(crate) kind: AccessKind,
    pub(crate) address: u16,
    pub(crate) value: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Debugger {
    next_id: Option<NonZeroU64>,
    pc_breakpoints: Vec<PcBreakpoint>,
    pub(crate) watchpoints: Vec<Watchpoint>,
    pub(crate) trace: TraceBuffer,
    suppressed_pc_breakpoint: Option<BreakpointId>,
}

impl Default for Debugger {
    fn default() -> Self {
        Self {
            next_id: NonZeroU64::new(1),
            pc_breakpoints: Vec::new(),
            watchpoints: Vec::new(),
            trace: TraceBuffer::default(),
            suppressed_pc_breakpoint: None,
        }
    }
}

impl Debugger {
    pub(crate) fn reset_execution(&mut self) {
        self.suppressed_pc_breakpoint = None;
        self.trace.entries.clear();
    }

    pub(crate) fn breakpoints(&self) -> Vec<BreakpointInfo> {
        let mut entries: Vec<_> = self
            .pc_breakpoints
            .iter()
            .map(|breakpoint| BreakpointInfo {
                id: breakpoint.id,
                kind: BreakpointKind::ProgramCounter,
                address: breakpoint.address,
                condition: breakpoint
                    .condition
                    .as_ref()
                    .map(|value| value.as_str().to_owned()),
            })
            .chain(self.watchpoints.iter().map(|watchpoint| {
                BreakpointInfo {
                    id: watchpoint.id,
                    kind: BreakpointKind::Watchpoint(watchpoint.kind),
                    address: watchpoint.address,
                    condition: watchpoint
                        .condition
                        .as_ref()
                        .map(|value| value.as_str().to_owned()),
                }
            }))
            .collect();
        entries.sort_by_key(|entry| entry.id.get());
        entries
    }

    pub(crate) fn add_pc_breakpoint(
        &mut self,
        address: u16,
        condition: Option<Condition>,
    ) -> Result<BreakpointId, DebuggerError> {
        if let Some(existing) = self
            .pc_breakpoints
            .iter_mut()
            .find(|breakpoint| breakpoint.address == address)
        {
            if condition.is_some() {
                existing.condition = condition;
            }
            return Ok(existing.id);
        }

        let id = self.allocate_id()?;
        self.pc_breakpoints.push(PcBreakpoint {
            id,
            address,
            condition,
        });
        Ok(id)
    }

    pub(crate) fn add_watchpoint(
        &mut self,
        kind: AccessKind,
        address: u16,
        condition: Option<Condition>,
    ) -> Result<BreakpointId, DebuggerError> {
        if let Some(existing) = self
            .watchpoints
            .iter_mut()
            .find(|watchpoint| watchpoint.kind == kind && watchpoint.address == address)
        {
            if condition.is_some() {
                existing.condition = condition;
            }
            return Ok(existing.id);
        }

        let id = self.allocate_id()?;
        self.watchpoints.push(Watchpoint {
            id,
            kind,
            address,
            condition,
        });
        Ok(id)
    }

    pub(crate) fn remove_breakpoint(&mut self, id: BreakpointId) -> bool {
        if let Some(index) = self
            .pc_breakpoints
            .iter()
            .position(|breakpoint| breakpoint.id == id)
        {
            self.pc_breakpoints.remove(index);
            if self.suppressed_pc_breakpoint == Some(id) {
                self.suppressed_pc_breakpoint = None;
            }
            return true;
        }

        if let Some(index) = self
            .watchpoints
            .iter()
            .position(|watchpoint| watchpoint.id == id)
        {
            self.watchpoints.remove(index);
            return true;
        }
        false
    }

    pub(crate) fn pc_breakpoint_before(
        &mut self,
        address: u16,
        regs: &Regs,
        mut peek: impl FnMut(u16) -> u8,
    ) -> Option<StopReason> {
        let suppressed = self.suppressed_pc_breakpoint.take();
        let breakpoint = self.pc_breakpoints.iter().find(|breakpoint| {
            breakpoint.address == address && Some(breakpoint.id) != suppressed
        })?;
        if breakpoint
            .condition
            .as_ref()
            .is_some_and(|condition| !condition.evaluate(regs, &mut peek))
        {
            return None;
        }
        self.suppressed_pc_breakpoint = Some(breakpoint.id);
        Some(StopReason::ProgramCounterBreakpoint {
            breakpoint_id: breakpoint.id,
            address,
        })
    }

    pub(crate) fn watchpoint_matches(
        &self,
        id: BreakpointId,
        regs: &Regs,
        mut peek: impl FnMut(u16) -> u8,
    ) -> bool {
        self.watchpoints
            .iter()
            .find(|watchpoint| watchpoint.id == id)
            .and_then(|watchpoint| watchpoint.condition.as_ref())
            .is_none_or(|condition| condition.evaluate(regs, &mut peek))
    }

    fn allocate_id(&mut self) -> Result<BreakpointId, DebuggerError> {
        let id = self.next_id.ok_or(DebuggerError::BreakpointIdExhausted)?;
        self.next_id = id.get().checked_add(1).and_then(NonZeroU64::new);
        Ok(BreakpointId(id))
    }
}
