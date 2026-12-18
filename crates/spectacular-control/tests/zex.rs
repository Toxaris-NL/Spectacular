use spectacular_core::{
    bus::{Bus, FlatBus},
    z80::Cpu,
};
use std::{fs, path::PathBuf};

const LOAD_ADDRESS: usize = 0x0100;
const MAX_INSTRUCTIONS: u64 = 20_000_000_000;

#[test]
#[ignore = "runs the zexdoc CP/M CPU oracle"]
fn zexdoc_passes() {
    run_and_check("zexdoc");
}

#[test]
#[ignore = "runs the zexall CP/M CPU oracle"]
fn zexall_passes() {
    run_and_check("zexall");
}

fn run_and_check(program: &str) {
    let output = run_program(program);
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("OK"),
        "{program} completed without reporting any OK results:\n{text}"
    );
    assert!(
        !text.contains("ERROR"),
        "{program} reported failures:\n{text}"
    );
}

fn run_program(program: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("testdata")
        .join("zex")
        .join(format!("{program}.com"));
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    assert!(
        LOAD_ADDRESS + bytes.len() <= 65536,
        "{} is too large for the flat CP/M memory image",
        path.display()
    );

    let mut bus = FlatBus::default();
    bus.mem[LOAD_ADDRESS..LOAD_ADDRESS + bytes.len()].copy_from_slice(&bytes);
    let mut cpu = Cpu::new();
    cpu.regs.pc = LOAD_ADDRESS as u16;
    cpu.regs.sp = 0xffff;
    let mut output = Vec::new();
    let mut instructions = 0;

    loop {
        if cpu.regs.pc == 0 {
            return output;
        }
        if cpu.regs.pc == 0x0005 {
            handle_bdos(&mut cpu, &mut bus, &mut output);
            continue;
        }
        assert!(
            instructions < MAX_INSTRUCTIONS,
            "{program} did not reach CP/M warm boot within {MAX_INSTRUCTIONS} instructions \
             (PC=0x{:04X}, AF=0x{:04X}, BC=0x{:04X}, DE=0x{:04X}, HL=0x{:04X}); \
             output so far:\n{}",
            cpu.regs.pc,
            cpu.regs.af,
            cpu.regs.bc,
            cpu.regs.de,
            cpu.regs.hl,
            String::from_utf8_lossy(&output),
        );
        cpu.step(&mut bus);
        instructions += 1;
    }
}

fn handle_bdos(cpu: &mut Cpu, bus: &mut FlatBus, output: &mut Vec<u8>) {
    match cpu.regs.bc as u8 {
        2 => output.push(cpu.regs.de as u8),
        9 => {
            let mut address = cpu.regs.de;
            let mut terminated = false;
            for _ in 0..=u16::MAX {
                let byte = bus.read(address);
                if byte == b'$' {
                    terminated = true;
                    break;
                }
                output.push(byte);
                address = address.wrapping_add(1);
            }
            assert!(terminated, "unterminated BDOS function 9 string");
        }
        function => panic!("unsupported CP/M BDOS function {function}"),
    }

    let low = bus.read(cpu.regs.sp);
    let high = bus.read(cpu.regs.sp.wrapping_add(1));
    cpu.regs.sp = cpu.regs.sp.wrapping_add(2);
    cpu.regs.pc = u16::from_le_bytes([low, high]);
}
