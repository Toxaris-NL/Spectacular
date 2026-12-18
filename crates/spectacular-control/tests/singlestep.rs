use serde_json::Value;
use spectacular_core::{
    bus::Bus,
    z80::{Cpu, Regs},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pins {
    Idle,
    MemoryRead,
    MemoryWrite,
    PortRead,
    PortWrite,
}

impl Pins {
    fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "----",
            Self::MemoryRead => "r-m-",
            Self::MemoryWrite => "-wm-",
            Self::PortRead => "r--i",
            Self::PortWrite => "-w-i",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Cycle {
    address: Option<u16>,
    data: Option<u8>,
    pins: Pins,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PortEvent {
    address: u16,
    data: u8,
    direction: String,
}

enum Access {
    MemoryRead { address: u16, data: u8, m1: bool },
    MemoryWrite { address: u16, data: u8 },
    PortRead { address: u16, data: u8 },
    PortWrite { address: u16, data: u8 },
}

struct TestBus {
    memory: Box<[u8; 65536]>,
    next_access: Option<(u16, u32)>,
    access: Option<Access>,
    last_address: u16,
    refresh_i: u8,
    refresh_r: u8,
    input_value: u8,
    cycles: Vec<Cycle>,
    ports: Vec<PortEvent>,
    writes: Vec<u16>,
}

impl TestBus {
    fn new() -> Self {
        Self {
            memory: Box::new([0; 65536]),
            next_access: None,
            access: None,
            last_address: 0,
            refresh_i: 0,
            refresh_r: 0,
            input_value: 0xff,
            cycles: Vec::new(),
            ports: Vec::new(),
            writes: Vec::new(),
        }
    }

    fn load(&mut self, initial: &Value, ports: &[PortEvent]) {
        self.memory.fill(0);
        for (address, value) in ram_pairs(initial) {
            self.memory[usize::from(address)] = value;
        }
        self.next_access = None;
        self.access = None;
        self.last_address = number(initial, "pc") as u16;
        self.refresh_i = number(initial, "i") as u8;
        self.refresh_r = number(initial, "r") as u8;
        self.input_value = ports
            .iter()
            .find(|port| port.direction == "r")
            .map_or(0xff, |port| port.data);
        self.cycles.clear();
        self.ports.clear();
        self.writes.clear();
    }

    fn begin_access(&mut self, address: u16) -> u32 {
        let (expected_address, tstates) = self
            .next_access
            .take()
            .expect("every CPU bus access must follow a contention hook");
        assert_eq!(
            expected_address, address,
            "contention address differs from access"
        );
        tstates
    }

    fn push_cycle(&mut self, address: u16, data: Option<u8>, pins: Pins) {
        self.last_address = address;
        self.cycles.push(Cycle {
            address: Some(address),
            data,
            pins,
        });
    }

    fn push_idle(&mut self, tstates: u32) {
        for _ in 0..tstates {
            self.push_cycle(self.last_address, None, Pins::Idle);
        }
    }

    fn push_memory_read(&mut self, address: u16, data: u8, m1: bool) {
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, None, Pins::MemoryRead);
        if m1 {
            let refresh = u16::from_be_bytes([self.refresh_i, self.refresh_r]);
            self.push_cycle(refresh, Some(data), Pins::Idle);
            self.push_cycle(refresh, None, Pins::Idle);
            self.refresh_r = (self.refresh_r & 0x80) | (self.refresh_r.wrapping_add(1) & 0x7f);
        } else {
            self.push_cycle(address, Some(data), Pins::Idle);
        }
    }

    fn push_memory_write(&mut self, address: u16, data: u8) {
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, Some(data), Pins::MemoryWrite);
        self.push_cycle(address, None, Pins::Idle);
    }

    fn push_port_read(&mut self, address: u16, data: u8) {
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, None, Pins::PortRead);
        self.push_cycle(address, Some(data), Pins::Idle);
    }

    fn push_port_write(&mut self, address: u16, data: u8) {
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, None, Pins::Idle);
        self.push_cycle(address, Some(data), Pins::PortWrite);
        self.push_cycle(address, None, Pins::Idle);
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        let tstates = self.begin_access(address);
        let data = self.memory[usize::from(address)];
        assert!(matches!(tstates, 3 | 4));
        self.access = Some(Access::MemoryRead {
            address,
            data,
            m1: tstates == 4,
        });
        data
    }

    fn write(&mut self, address: u16, data: u8) {
        let tstates = self.begin_access(address);
        assert_eq!(tstates, 3);
        self.memory[usize::from(address)] = data;
        self.writes.push(address);
        self.access = Some(Access::MemoryWrite { address, data });
    }

    fn port_in(&mut self, address: u16) -> u8 {
        let tstates = self.begin_access(address);
        assert_eq!(tstates, 4);
        let data = self.input_value;
        self.ports.push(PortEvent {
            address,
            data,
            direction: "r".to_owned(),
        });
        self.access = Some(Access::PortRead { address, data });
        data
    }

    fn port_out(&mut self, address: u16, data: u8) {
        let tstates = self.begin_access(address);
        assert_eq!(tstates, 4);
        self.ports.push(PortEvent {
            address,
            data,
            direction: "w".to_owned(),
        });
        self.access = Some(Access::PortWrite { address, data });
    }

    fn tick(&mut self, tstates: u32) {
        match self.access.take() {
            Some(Access::MemoryRead { address, data, m1 }) => {
                assert_eq!(tstates, if m1 { 4 } else { 3 });
                self.push_memory_read(address, data, m1);
            }
            Some(Access::MemoryWrite { address, data }) => {
                assert_eq!(tstates, 3);
                self.push_memory_write(address, data);
            }
            Some(Access::PortRead { address, data }) => {
                assert_eq!(tstates, 4);
                self.push_port_read(address, data);
            }
            Some(Access::PortWrite { address, data }) => {
                assert_eq!(tstates, 4);
                self.push_port_write(address, data);
            }
            None => {
                assert!(
                    self.next_access.is_none(),
                    "contention hook lacks a bus access"
                );
                self.push_idle(tstates);
            }
        }
    }

    fn contend(&mut self, address: u16, tstates: u32) {
        assert!(self.next_access.is_none(), "consecutive contention hooks");
        assert!(self.access.is_none(), "access was not followed by a tick");
        self.next_access = Some((address, tstates));
    }
}

#[test]
#[ignore = "large local oracle corpus; run with --ignored"]
fn singlestep_v1_matches_registers_ram_and_bus_cycles() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let oracle_dir = root.join("testdata").join("singlesteptests").join("v1");
    assert!(
        oracle_dir.is_dir(),
        "SingleStepTests oracle data unavailable at {}",
        oracle_dir.display()
    );

    let selected_file = env::var("SPECTACULAR_SINGLESTEP_FILE").ok();
    let selected_case = env::var("SPECTACULAR_SINGLESTEP_CASE").ok().map(|case| {
        case.parse::<usize>()
            .expect("case index must be an integer")
    });
    assert!(
        selected_case.is_none() || selected_file.is_some(),
        "SPECTACULAR_SINGLESTEP_CASE requires SPECTACULAR_SINGLESTEP_FILE"
    );

    let mut files = fs::read_dir(&oracle_dir)
        .expect("read SingleStepTests oracle directory")
        .map(|entry| entry.expect("read oracle directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect::<Vec<_>>();
    files.sort();

    let mut bus = TestBus::new();
    let mut matched_file = selected_file.is_none();
    for path in files {
        if let Some(selected) = &selected_file {
            if path.file_name().and_then(|name| name.to_str()) != Some(selected.as_str()) {
                continue;
            }
            matched_file = true;
        }
        run_file(&path, selected_case, &mut bus);
    }
    assert!(
        matched_file,
        "SingleStepTests file {:?} not found in {}",
        selected_file,
        oracle_dir.display()
    );
}

fn run_file(path: &Path, selected_case: Option<usize>, bus: &mut TestBus) {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let tests: Vec<Value> = serde_json::from_slice(&bytes)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    let start = selected_case.unwrap_or(0);
    let end = selected_case.map_or(tests.len(), |case| case + 1);
    assert!(
        end <= tests.len(),
        "case index {} is outside {} ({} cases)",
        end - 1,
        path.display(),
        tests.len()
    );

    for (index, test) in tests.iter().enumerate().take(end).skip(start) {
        run_case(path, index, test, bus);
    }
}

fn run_case(path: &Path, index: usize, test: &Value, bus: &mut TestBus) {
    let name = test["name"].as_str().expect("test name");
    let initial = &test["initial"];
    let final_state = &test["final"];
    let expected_ports = port_events(&test["ports"]);

    let mut cpu = Cpu::new();
    cpu.regs = registers(initial);
    bus.load(initial, &expected_ports);
    cpu.step(bus);

    compare_registers(path, index, name, &cpu.regs, final_state);
    compare_ram(path, index, name, initial, final_state, bus);
    compare_cycles(path, index, name, &test["cycles"], &bus.cycles);
    assert_eq!(
        bus.ports,
        expected_ports,
        "{} case {} ({}): port events differ",
        path.display(),
        index,
        name
    );
}

fn registers(state: &Value) -> Regs {
    Regs {
        af: u16::from_be_bytes([number(state, "a") as u8, number(state, "f") as u8]),
        bc: u16::from_be_bytes([number(state, "b") as u8, number(state, "c") as u8]),
        de: u16::from_be_bytes([number(state, "d") as u8, number(state, "e") as u8]),
        hl: u16::from_be_bytes([number(state, "h") as u8, number(state, "l") as u8]),
        af_: number(state, "af_") as u16,
        bc_: number(state, "bc_") as u16,
        de_: number(state, "de_") as u16,
        hl_: number(state, "hl_") as u16,
        ix: number(state, "ix") as u16,
        iy: number(state, "iy") as u16,
        sp: number(state, "sp") as u16,
        pc: number(state, "pc") as u16,
        i: number(state, "i") as u8,
        r: number(state, "r") as u8,
        p: number(state, "p") != 0,
        wz: number(state, "wz") as u16,
        iff1: number(state, "iff1") != 0,
        iff2: number(state, "iff2") != 0,
        im: number(state, "im") as u8,
        halted: false,
        q: number(state, "q") as u8,
        ei_pending: number(state, "ei") != 0,
    }
}

fn compare_registers(path: &Path, index: usize, name: &str, actual: &Regs, expected: &Value) {
    let [a, f] = actual.af.to_be_bytes();
    let [b, c] = actual.bc.to_be_bytes();
    let [d, e] = actual.de.to_be_bytes();
    let [h, l] = actual.hl.to_be_bytes();
    let actual_values = [
        ("a", u64::from(a)),
        ("f", u64::from(f)),
        ("b", u64::from(b)),
        ("c", u64::from(c)),
        ("d", u64::from(d)),
        ("e", u64::from(e)),
        ("h", u64::from(h)),
        ("l", u64::from(l)),
        ("af_", u64::from(actual.af_)),
        ("bc_", u64::from(actual.bc_)),
        ("de_", u64::from(actual.de_)),
        ("hl_", u64::from(actual.hl_)),
        ("ix", u64::from(actual.ix)),
        ("iy", u64::from(actual.iy)),
        ("sp", u64::from(actual.sp)),
        ("pc", u64::from(actual.pc)),
        ("i", u64::from(actual.i)),
        ("r", u64::from(actual.r)),
        ("p", u64::from(actual.p)),
        ("wz", u64::from(actual.wz)),
        ("iff1", u64::from(actual.iff1)),
        ("iff2", u64::from(actual.iff2)),
        ("im", u64::from(actual.im)),
        ("ei", u64::from(actual.ei_pending)),
        ("q", u64::from(actual.q)),
    ];
    for (field, value) in actual_values {
        assert_eq!(
            number(expected, field),
            value,
            "{} case {} ({}) register {}",
            path.display(),
            index,
            name,
            field
        );
    }
}

fn compare_ram(
    path: &Path,
    index: usize,
    name: &str,
    initial: &Value,
    final_state: &Value,
    bus: &TestBus,
) {
    let initial_ram = ram_pairs(initial);
    let final_ram = ram_pairs(final_state);
    for address in initial_ram
        .iter()
        .chain(&final_ram)
        .map(|(address, _)| address)
        .chain(&bus.writes)
    {
        let expected = final_ram
            .iter()
            .rev()
            .find(|(candidate, _)| candidate == address)
            .or_else(|| {
                initial_ram
                    .iter()
                    .rev()
                    .find(|(candidate, _)| candidate == address)
            })
            .map_or(0, |(_, value)| *value);
        let actual = bus.memory[usize::from(*address)];
        assert_eq!(
            expected,
            actual,
            "{} case {} ({}): RAM at 0x{:04X}",
            path.display(),
            index,
            name,
            address
        );
    }
}

fn compare_cycles(path: &Path, index: usize, name: &str, expected: &Value, actual: &[Cycle]) {
    let expected = expected.as_array().expect("cycle array");
    assert_eq!(
        expected.len(),
        actual.len(),
        "{} case {} ({}): cycle count differs",
        path.display(),
        index,
        name
    );
    for (cycle_index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        let expected = expected.as_array().expect("cycle tuple");
        let expected_address = optional_number(&expected[0]).map(|address| address as u16);
        let expected_data = optional_number(&expected[1]).map(|data| data as u8);
        let expected_pins = expected[2].as_str().expect("cycle pins");
        if let Some(address) = expected_address {
            assert_eq!(
                actual.address,
                Some(address),
                "{} case {} ({}): cycle {} address",
                path.display(),
                index,
                name,
                cycle_index
            );
        }
        if let Some(data) = expected_data {
            assert_eq!(
                actual.data,
                Some(data),
                "{} case {} ({}): cycle {} data",
                path.display(),
                index,
                name,
                cycle_index
            );
        }
        assert_eq!(
            actual.pins.as_str(),
            expected_pins,
            "{} case {} ({}): cycle {} pins",
            path.display(),
            index,
            name,
            cycle_index
        );
    }
}

fn port_events(value: &Value) -> Vec<PortEvent> {
    value.as_array().map_or_else(Vec::new, |ports| {
        ports
            .iter()
            .map(|port| {
                let values = port.as_array().expect("port tuple");
                PortEvent {
                    address: values[0].as_u64().expect("port address") as u16,
                    data: values[1].as_u64().expect("port data") as u8,
                    direction: values[2].as_str().expect("port direction").to_owned(),
                }
            })
            .collect()
    })
}

fn ram_pairs(state: &Value) -> Vec<(u16, u8)> {
    state["ram"]
        .as_array()
        .expect("RAM pairs")
        .iter()
        .map(|pair| {
            let pair = pair.as_array().expect("RAM tuple");
            (
                pair[0].as_u64().expect("RAM address") as u16,
                pair[1].as_u64().expect("RAM value") as u8,
            )
        })
        .collect()
}

fn number(state: &Value, field: &str) -> u64 {
    state[field]
        .as_u64()
        .unwrap_or_else(|| panic!("expected numeric field {field}"))
}

fn optional_number(value: &Value) -> Option<u64> {
    if value.is_null() {
        None
    } else {
        Some(
            value
                .as_u64()
                .expect("cycle value must be an integer or null"),
        )
    }
}
