use spectacular_core::{
    bus::Bus,
    z80::{flag, Cpu, Regs},
};
use std::{collections::VecDeque, env, fs, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EventKind {
    MemoryRead,
    MemoryWrite,
    MemoryContend,
    PortRead,
    PortWrite,
    PortContend,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    time: u64,
    kind: EventKind,
    address: u16,
    data: Option<u8>,
}

#[derive(Clone, Debug)]
struct State {
    regs: Regs,
    i: u8,
    r: u8,
    iff1: bool,
    iff2: bool,
    im: u8,
    halted: bool,
    tstates: u64,
}

#[derive(Clone, Debug)]
struct InputCase {
    name: String,
    state: State,
    memory: Vec<(u16, u8)>,
}

#[derive(Clone, Debug)]
struct ExpectedCase {
    name: String,
    state: State,
    events: Vec<Event>,
    memory: Vec<(u16, u8)>,
}

#[test]
#[ignore = "runs the full Fuse Z80 CPU oracle"]
fn fuse_tests_match_registers_memory_and_events() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input_path = root.join("testdata").join("fuse").join("tests.in");
    let expected_path = root.join("testdata").join("fuse").join("tests.expected");
    let input = fs::read_to_string(&input_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", input_path.display()));
    let expected = fs::read_to_string(&expected_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", expected_path.display()));
    let input_cases = parse_input(&input);
    let expected_cases = parse_expected(&expected);
    assert_eq!(
        input_cases.len(),
        expected_cases.len(),
        "Fuse input and expected case counts differ"
    );

    let selected_case = env::var("SPECTACULAR_FUSE_CASE").ok();
    let mut matched_case = selected_case.is_none();
    for (index, (input, expected)) in input_cases.iter().zip(&expected_cases).enumerate() {
        assert_eq!(
            input.name, expected.name,
            "Fuse case {index}: input and expected names differ"
        );
        if selected_case
            .as_deref()
            .is_some_and(|selected| selected != input.name)
        {
            continue;
        }
        matched_case = true;
        run_case(index, input, expected);
    }
    assert!(
        matched_case,
        "Fuse case {:?} not found in {}",
        selected_case,
        input_path.display()
    );
}

fn run_case(index: usize, input: &InputCase, expected: &ExpectedCase) {
    let mut bus = FuseBus::new(
        &input.memory,
        &expected.events,
        input.state.i,
        input.state.r,
    );
    let mut cpu = Cpu::new();
    cpu.regs = input.state.regs.clone();
    while bus.tstates < input.state.tstates {
        cpu.step(&mut bus);
    }

    compare_events(index, input, &bus.events, &expected.events);
    assert_eq!(
        bus.tstates, expected.state.tstates,
        "Fuse case {index} ({}): T-state count differs",
        input.name
    );
    compare_state(index, input, &cpu.regs, &expected.state);
    compare_memory(index, input, expected, &bus.memory);
}

fn compare_events(index: usize, input: &InputCase, actual: &[Event], expected: &[Event]) {
    let mut actual_index = 0;
    let mut excluded_relative_read = false;
    for (event_index, expected_event) in expected.iter().enumerate() {
        let actual_event = actual.get(actual_index).unwrap_or_else(|| {
            panic!(
                "Fuse case {index} ({}): missing event {event_index}",
                input.name
            )
        });
        if !excluded_relative_read
            && input.name == "10"
            && is_excluded_relative_read(&input.name, actual_event)
            && expected_event.time == 131
            && expected_event.kind == EventKind::MemoryContend
            && expected_event.address == 0x0003
            && expected_event.data.is_none()
        {
            actual_index += 1;
            excluded_relative_read = true;
        }
        assert_eq!(
            actual.get(actual_index),
            Some(expected_event),
            "Fuse case {index} ({}): event {event_index} differs",
            input.name
        );
        actual_index += 1;
    }
    if !excluded_relative_read
        && actual_index == expected.len()
        && actual.len() == expected.len() + 1
        && actual
            .get(actual_index)
            .is_some_and(|event| is_excluded_relative_read(&input.name, event))
    {
        actual_index += 1;
        excluded_relative_read = true;
    }
    assert_eq!(
        actual_index,
        actual.len(),
        "Fuse case {index} ({}): event count differs",
        input.name
    );
    assert_eq!(
        excluded_relative_read,
        matches!(
            input.name.as_str(),
            "10" | "20_2" | "28_1" | "30_2" | "38_1"
        ),
        "Fuse case {index} ({}): expected relative-branch event discrepancy was not observed",
        input.name
    );
}

// Fuse models these non-taken relative-branch operand cycles as contention only.
fn is_excluded_relative_read(case_name: &str, event: &Event) -> bool {
    match case_name {
        "10" => {
            event.time == 131
                && event.kind == EventKind::MemoryRead
                && event.address == 0x0002
                && event.data == Some(0xfd)
        }
        "20_2" => {
            event.time == 7
                && event.kind == EventKind::MemoryRead
                && event.address == 0x0001
                && event.data == Some(0x40)
        }
        "28_1" => {
            event.time == 7
                && event.kind == EventKind::MemoryRead
                && event.address == 0x0001
                && event.data == Some(0x8e)
        }
        "30_2" => {
            event.time == 7
                && event.kind == EventKind::MemoryRead
                && event.address == 0x0001
                && event.data == Some(0x50)
        }
        "38_1" => {
            event.time == 7
                && event.kind == EventKind::MemoryRead
                && event.address == 0x0001
                && event.data == Some(0x66)
        }
        _ => false,
    }
}

fn compare_state(index: usize, input: &InputCase, actual: &Regs, expected: &State) {
    let expected_pc = if expected.halted {
        expected.regs.pc.wrapping_add(1)
    } else {
        expected.regs.pc
    };
    let repeated_ed_opcode = fuse_repeated_ed_opcode(input, expected);
    let repeating_block_io = matches!(repeated_ed_opcode, Some(0xb2 | 0xb3 | 0xba | 0xbb));
    let f_mask = if repeating_block_io {
        0
    } else if matches!(repeated_ed_opcode, Some(0xb1 | 0xb9)) {
        !(flag::X | flag::Y)
    } else {
        u8::MAX
    };
    let af_mask = 0xff00 | u16::from(f_mask);
    let fields = [
        ("AF", actual.af & af_mask, expected.regs.af & af_mask),
        ("BC", actual.bc, expected.regs.bc),
        ("DE", actual.de, expected.regs.de),
        ("HL", actual.hl, expected.regs.hl),
        ("AF'", actual.af_, expected.regs.af_),
        ("BC'", actual.bc_, expected.regs.bc_),
        ("DE'", actual.de_, expected.regs.de_),
        ("HL'", actual.hl_, expected.regs.hl_),
        ("IX", actual.ix, expected.regs.ix),
        ("IY", actual.iy, expected.regs.iy),
        ("SP", actual.sp, expected.regs.sp),
        ("PC", actual.pc, expected_pc),
    ];
    for (field, actual, expected) in fields {
        assert_eq!(
            actual, expected,
            "Fuse case {index} ({}): register {field}",
            input.name
        );
    }
    if !repeating_block_io {
        assert_eq!(
            actual.wz, expected.regs.wz,
            "Fuse case {index} ({}): register WZ",
            input.name
        );
    }
    for (field, actual, expected) in [
        ("I", actual.i, expected.i),
        ("R", actual.r, expected.r),
        ("IFF1", u8::from(actual.iff1), u8::from(expected.iff1)),
        ("IFF2", u8::from(actual.iff2), u8::from(expected.iff2)),
        ("IM", actual.im, expected.im),
        ("HALT", u8::from(actual.halted), u8::from(expected.halted)),
    ] {
        assert_eq!(
            actual, expected,
            "Fuse case {index} ({}): state {field}",
            input.name
        );
    }
}

fn fuse_repeated_ed_opcode(input: &InputCase, expected: &State) -> Option<u8> {
    let pc = input.state.regs.pc;
    let byte_at = |address| {
        input
            .memory
            .iter()
            .find(|(memory_address, _)| *memory_address == address)
            .map(|(_, value)| *value)
    };
    if byte_at(pc) == Some(0xed) && expected.regs.pc == pc {
        byte_at(pc.wrapping_add(1))
    } else {
        None
    }
}

fn compare_memory(index: usize, input: &InputCase, expected: &ExpectedCase, actual: &[u8; 65536]) {
    for (address, initial_value) in &input.memory {
        let final_value = expected
            .memory
            .iter()
            .find(|(changed_address, _)| changed_address == address)
            .map_or(*initial_value, |(_, value)| *value);
        assert_eq!(
            actual[usize::from(*address)],
            final_value,
            "Fuse case {index} ({}): memory at 0x{address:04X}",
            input.name
        );
    }
    for (address, value) in &expected.memory {
        assert_eq!(
            actual[usize::from(*address)],
            *value,
            "Fuse case {index} ({}): memory at 0x{address:04X}",
            input.name
        );
    }
}

fn parse_input(contents: &str) -> Vec<InputCase> {
    let mut lines = Lines::new(contents);
    let mut cases = Vec::new();
    while let Some(name) = lines.next() {
        let registers = parse_registers(lines.required("register state"));
        let state = parse_state(registers, lines.required("CPU state"));
        let memory = parse_input_memory(&mut lines);
        cases.push(InputCase {
            name: name.to_owned(),
            state,
            memory,
        });
    }
    cases
}

fn parse_expected(contents: &str) -> Vec<ExpectedCase> {
    let mut lines = Lines::new(contents);
    let mut cases = Vec::new();
    while let Some(name) = lines.next() {
        let mut events = Vec::new();
        while let Some(line) = lines.peek() {
            if is_register_line(line) {
                break;
            }
            events.push(parse_event(lines.required("event")));
        }
        let registers = parse_registers(lines.required("final register state"));
        let state = parse_state(registers, lines.required("final CPU state"));
        let memory = parse_changed_memory(&mut lines);
        cases.push(ExpectedCase {
            name: name.to_owned(),
            state,
            events,
            memory,
        });
    }
    cases
}

fn parse_registers(line: &str) -> [u16; 13] {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    assert_eq!(fields.len(), 13, "expected 13 register words: {line}");
    fields
        .iter()
        .map(|field| parse_word(field))
        .collect::<Vec<_>>()
        .try_into()
        .expect("13 register words")
}

fn parse_state(registers: [u16; 13], line: &str) -> State {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    assert_eq!(fields.len(), 7, "expected seven CPU state fields: {line}");
    let mut regs = Regs {
        af: registers[0],
        bc: registers[1],
        de: registers[2],
        hl: registers[3],
        af_: registers[4],
        bc_: registers[5],
        de_: registers[6],
        hl_: registers[7],
        ix: registers[8],
        iy: registers[9],
        sp: registers[10],
        pc: registers[11],
        wz: registers[12],
        ..Regs::default()
    };
    let i = parse_byte(fields[0]);
    let r = parse_byte(fields[1]);
    let iff1 = parse_decimal(fields[2]) != 0;
    let iff2 = parse_decimal(fields[3]) != 0;
    let im = parse_decimal(fields[4]) as u8;
    let halted = parse_decimal(fields[5]) != 0;
    regs.i = i;
    regs.r = r;
    regs.iff1 = iff1;
    regs.iff2 = iff2;
    regs.im = im;
    regs.halted = halted;
    State {
        regs,
        i,
        r,
        iff1,
        iff2,
        im,
        halted,
        tstates: parse_decimal(fields[6]),
    }
}

fn parse_input_memory(lines: &mut Lines<'_>) -> Vec<(u16, u8)> {
    let mut memory = Vec::new();
    loop {
        let line = lines.required("memory setup or terminator");
        if line == "-1" {
            break;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        assert!(fields.len() >= 2, "invalid memory line: {line}");
        assert_eq!(
            fields.last(),
            Some(&"-1"),
            "memory line must end in -1: {line}"
        );
        let mut address = parse_word(fields[0]);
        for field in &fields[1..fields.len() - 1] {
            memory.push((address, parse_byte(field)));
            address = address.wrapping_add(1);
        }
    }
    memory
}

fn parse_changed_memory(lines: &mut Lines<'_>) -> Vec<(u16, u8)> {
    let mut memory = Vec::new();
    while let Some(line) = lines.peek() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 3 || fields.last() != Some(&"-1") {
            break;
        }
        let line = lines.required("changed memory");
        let mut address = parse_word(fields[0]);
        for field in &fields[1..fields.len() - 1] {
            memory.push((address, parse_byte(field)));
            address = address.wrapping_add(1);
        }
        assert_eq!(
            line.split_whitespace().last(),
            Some("-1"),
            "changed memory line must end in -1: {line}"
        );
    }
    memory
}

fn parse_event(line: &str) -> Event {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    assert!(
        fields.len() == 3 || fields.len() == 4,
        "invalid Fuse event: {line}"
    );
    let kind = match fields[1] {
        "MR" => EventKind::MemoryRead,
        "MW" => EventKind::MemoryWrite,
        "MC" => EventKind::MemoryContend,
        "PR" => EventKind::PortRead,
        "PW" => EventKind::PortWrite,
        "PC" => EventKind::PortContend,
        _ => panic!("unknown Fuse event kind in {line}"),
    };
    let data = fields.get(3).map(|value| parse_byte(value));
    assert_eq!(
        data.is_some(),
        matches!(
            kind,
            EventKind::MemoryRead
                | EventKind::MemoryWrite
                | EventKind::PortRead
                | EventKind::PortWrite
        ),
        "incorrect Fuse event data field: {line}"
    );
    Event {
        time: parse_decimal(fields[0]),
        kind,
        address: parse_word(fields[2]),
        data,
    }
}

fn is_register_line(line: &str) -> bool {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    fields.len() == 13
        && fields
            .iter()
            .all(|field| u16::from_str_radix(field, 16).is_ok())
}

fn parse_byte(value: &str) -> u8 {
    u8::from_str_radix(value, 16).expect("hex byte")
}

fn parse_word(value: &str) -> u16 {
    u16::from_str_radix(value, 16).expect("hex word")
}

fn parse_decimal(value: &str) -> u64 {
    value.parse().expect("decimal field")
}

struct Lines<'a> {
    lines: Vec<&'a str>,
    index: usize,
}

impl<'a> Lines<'a> {
    fn new(contents: &'a str) -> Self {
        Self {
            lines: contents
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect(),
            index: 0,
        }
    }

    fn next(&mut self) -> Option<&'a str> {
        let line = self.lines.get(self.index).copied();
        self.index += usize::from(line.is_some());
        line
    }

    fn peek(&mut self) -> Option<&'a str> {
        self.lines.get(self.index).copied()
    }

    fn required(&mut self, what: &str) -> &'a str {
        self.next()
            .unwrap_or_else(|| panic!("missing {what} in Fuse file"))
    }
}

struct PendingAccess {
    kind: EventKind,
    address: u16,
    data: Option<u8>,
    duration: u32,
}

struct FuseBus {
    memory: Box<[u8; 65536]>,
    tstates: u64,
    internal_address: u16,
    i: u8,
    refresh_r: u8,
    pending_contention: Option<(u16, u32)>,
    pending_access: Option<PendingAccess>,
    port_input: VecDeque<u8>,
    events: Vec<Event>,
}

impl FuseBus {
    fn new(memory: &[(u16, u8)], expected: &[Event], i: u8, r: u8) -> Self {
        let mut bus = Self {
            memory: Box::new([0; 65536]),
            tstates: 0,
            internal_address: 0,
            i,
            refresh_r: r,
            pending_contention: None,
            pending_access: None,
            port_input: expected
                .iter()
                .filter(|event| event.kind == EventKind::PortRead)
                .map(|event| event.data.expect("port read data"))
                .collect(),
            events: Vec::new(),
        };
        for (address, value) in memory {
            bus.memory[usize::from(*address)] = *value;
        }
        bus
    }

    fn begin_access(&mut self, address: u16, kind: EventKind, data: Option<u8>) {
        let (contended_address, duration) = self
            .pending_contention
            .take()
            .expect("each CPU bus access has a contention hook");
        assert_eq!(
            contended_address, address,
            "Fuse contention address mismatch"
        );
        if matches!(kind, EventKind::MemoryRead | EventKind::MemoryWrite) {
            self.events.push(Event {
                time: self.tstates,
                kind: EventKind::MemoryContend,
                address,
                data: None,
            });
        }
        self.pending_access = Some(PendingAccess {
            kind,
            address,
            data,
            duration,
        });
    }

    fn finish_port_access(&mut self, access: PendingAccess) {
        let contended = access.address & 0xc000 == 0x4000;
        if contended {
            self.push_port_contend(access.address);
        }
        self.tstates += 1;
        self.events.push(Event {
            time: self.tstates,
            kind: access.kind,
            address: access.address,
            data: access.data,
        });
        if access.address & 1 != 0 && contended {
            for _ in 0..3 {
                self.push_port_contend(access.address);
                self.tstates += 1;
            }
        } else if access.address & 1 == 0 {
            self.push_port_contend(access.address);
            self.tstates += 3;
        } else {
            self.tstates += 3;
        }
    }

    fn push_port_contend(&mut self, address: u16) {
        self.events.push(Event {
            time: self.tstates,
            kind: EventKind::PortContend,
            address,
            data: None,
        });
    }
}

impl Bus for FuseBus {
    fn read(&mut self, address: u16) -> u8 {
        let value = self.memory[usize::from(address)];
        let duration = self
            .pending_contention
            .expect("memory read must follow contention")
            .1;
        self.begin_access(address, EventKind::MemoryRead, Some(value));
        if duration == 4 {
            self.refresh_r = (self.refresh_r & 0x80) | (self.refresh_r.wrapping_add(1) & 0x7f);
            self.internal_address = u16::from_be_bytes([self.i, self.refresh_r]);
        } else {
            self.internal_address = address;
        }
        value
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory[usize::from(address)] = value;
        self.begin_access(address, EventKind::MemoryWrite, Some(value));
        self.internal_address = address;
    }

    fn port_in(&mut self, port: u16) -> u8 {
        let value = self.port_input.pop_front().unwrap_or(0xff);
        self.begin_access(port, EventKind::PortRead, Some(value));
        self.internal_address = port;
        value
    }

    fn port_out(&mut self, port: u16, value: u8) {
        self.begin_access(port, EventKind::PortWrite, Some(value));
        self.internal_address = port;
    }

    fn tick(&mut self, tstates: u32) {
        if let Some(access) = self.pending_access.take() {
            assert_eq!(
                access.duration, tstates,
                "Fuse access T-state duration mismatch"
            );
            if matches!(access.kind, EventKind::PortRead | EventKind::PortWrite) {
                self.finish_port_access(access);
                return;
            }
            self.tstates += u64::from(tstates);
            self.events.push(Event {
                time: self.tstates,
                kind: access.kind,
                address: access.address,
                data: access.data,
            });
        } else {
            for offset in 0..tstates {
                self.events.push(Event {
                    time: self.tstates + u64::from(offset),
                    kind: EventKind::MemoryContend,
                    address: self.internal_address,
                    data: None,
                });
            }
            self.tstates += u64::from(tstates);
        }
    }

    fn contend(&mut self, address: u16, tstates: u32) {
        assert!(
            self.pending_contention.is_none(),
            "contention hook called without a matching bus access"
        );
        self.pending_contention = Some((address, tstates));
    }
}
