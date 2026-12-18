use spectacular_core::{
    debugger::{DebuggerFrameResult, StopReason},
    formats::tap::{self, Tape},
    keyboard::Key,
    machine::Machine,
    memory::ROM_SIZE,
    tape::{LoadMode, Phase, Transport},
};
use std::{collections::BTreeSet, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn boot() -> Machine {
    let path = root().join("roms").join("spec48.rom");
    let rom: [u8; ROM_SIZE] = fs::read(&path)
        .unwrap_or_else(|error| panic!("licensed ROM {}: {error}", path.display()))
        .try_into()
        .expect("reference ROM must be 16 KiB");
    let mut machine = Machine::new(rom);
    for _ in 0..400 {
        machine.run_frame();
        if machine.key_request_pending() {
            return machine;
        }
    }
    panic!("ROM did not reach keyboard input after boot");
}

fn enter_load(machine: &mut Machine) {
    machine.key(Key::J, true);
    for _ in 0..5 {
        machine.run_frame();
    }
    machine.key(Key::J, false);
    for _ in 0..5 {
        machine.run_frame();
    }
    machine.set_typing_timing(5, 5).unwrap();
    machine.type_text("\"\"\n").unwrap();
}

fn block(output: &mut Vec<u8>, flag: u8, payload: &[u8]) {
    let length = u16::try_from(payload.len() + 2).unwrap();
    output.extend(length.to_le_bytes());
    output.push(flag);
    output.extend(payload);
    output.push(payload.iter().fold(flag, |xor, byte| xor ^ byte));
}

fn header(output: &mut Vec<u8>, kind: u8, name: &[u8; 10], length: usize, p1: u16, p2: u16) {
    let mut bytes = vec![kind];
    bytes.extend(name);
    bytes.extend(u16::try_from(length).unwrap().to_le_bytes());
    bytes.extend(p1.to_le_bytes());
    bytes.extend(p2.to_le_bytes());
    assert_eq!(bytes.len(), 17);
    block(output, 0, &bytes);
}

fn basic_line(output: &mut Vec<u8>, number: u16, text: &[u8]) {
    output.extend(number.to_be_bytes());
    output.extend(u16::try_from(text.len() + 1).unwrap().to_le_bytes());
    output.extend(text);
    output.push(13);
}

fn sample() -> (Vec<u8>, Vec<u8>) {
    let mut program = Vec::new();
    // Tokens verified in the local ROM table: LOAD, CODE, SCREEN$, RANDOMIZE, USR, PRINT, STOP.
    basic_line(&mut program, 10, &[0xEF, b'"', b'"', 0xAF]);
    basic_line(&mut program, 20, &[0xEF, b'"', b'"', 0xAA]);
    let mut call = vec![0xF9, 0xC0];
    call.extend(b"32768");
    call.extend([0x0E, 0, 0, 0, 0x80, 0]);
    basic_line(&mut program, 30, &call);
    let mut print = vec![0xF5, b'"'];
    print.extend(b"M7 TAPE OK");
    print.push(b'"');
    basic_line(&mut program, 40, &print);
    basic_line(&mut program, 50, &[0xE2]);
    let code = [0x3E, 0xA7, 0x32, 0, 0xA0, 0xC9];
    let mut screen: Vec<u8> = (0..6144).map(|i| ((i * 37) ^ (i >> 4)) as u8).collect();
    screen.extend((0..768).map(|i| 0x40 | (((i / 32) % 8) << 3) as u8 | (i % 7) as u8));
    let mut bytes = Vec::new();
    header(
        &mut bytes,
        0,
        b"M7 BASIC  ",
        program.len(),
        10,
        program.len() as u16,
    );
    block(&mut bytes, 0xFF, &program);
    header(&mut bytes, 3, b"M7 CODE   ", code.len(), 0x8000, 0x8000);
    block(&mut bytes, 0xFF, &code);
    header(&mut bytes, 3, b"M7 SCREEN ", screen.len(), 0x4000, 0x8000);
    block(&mut bytes, 0xFF, &screen);
    (bytes, screen)
}

fn pulse_duration(tape: &Tape) -> u64 {
    tape.blocks()
        .iter()
        .map(|block| {
            let pilot = if block.flag() < 128 { 8063 } else { 3223 };
            let data: u64 = block
                .raw()
                .iter()
                .flat_map(|byte| {
                    (0..8).map(move |bit| {
                        if byte & (1 << bit) == 0 {
                            1710u64
                        } else {
                            3420
                        }
                    })
                })
                .sum();
            pilot * 2168 + 667 + 735 + data + 3_500_000
        })
        .sum()
}

fn frame_collect(machine: &mut Machine, output: &mut String) -> Option<u16> {
    loop {
        match machine.run_debugger_frame_batch(256) {
            DebuggerFrameResult::FrameCompleted => return None,
            DebuggerFrameResult::BatchLimitReached { .. } => {}
            DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
                address: 0x0010,
                ..
            }) => {
                let a = machine.regs().af.to_be_bytes()[0];
                if (32..=126).contains(&a) {
                    output.push(char::from(a));
                } else if a == 13 {
                    output.push('\n');
                }
                assert_eq!(machine.debugger_step(), None);
            }
            DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
                address, ..
            }) => return Some(address),
            other => panic!("unexpected loader stop: {other:?}"),
        }
    }
}

#[test]
#[ignore = "boots the locally licensed ROM and loads the authored TAP in all modes"]
fn authored_basic_screen_and_completion_load_through_the_rom_in_all_modes() {
    let (bytes, screen) = sample();
    if let Some(path) = std::env::var_os("SPECTACULAR_TAPE_SAMPLE_OUT") {
        fs::write(&path, &bytes).expect("export authored manual-check tape");
    }
    let tape = tap::read(&bytes).unwrap();
    assert_eq!(tape.blocks().len(), 6);
    assert!(tape.blocks().iter().all(|block| block.checksum_valid()));
    assert_eq!(tape.blocks()[4].header().unwrap().data_length, 6912);
    assert_eq!(tape.blocks()[5].raw().len(), 6914);
    let full_duration = pulse_duration(&tape);
    let mut realtime_elapsed = None;
    for mode in [LoadMode::Realtime, LoadMode::Accelerated, LoadMode::Instant] {
        let mut machine = boot();
        machine.tape_mut().set_mode(mode).unwrap();
        machine.tape_mut().insert(tape.clone());
        let entry = machine.add_pc_breakpoint(0x8000).unwrap();
        machine.add_pc_breakpoint(0x0010).unwrap();
        let start = machine.tstates();
        enter_load(&mut machine);
        machine.tape_mut().play().unwrap();
        let deadline = start + full_duration + 30_000_000;
        let mut partial = false;
        let mut stripes = false;
        let mut reached_code = false;
        let mut output = String::new();
        while machine.tstates() < deadline {
            if let Some(address) = frame_collect(&mut machine, &mut output) {
                assert_eq!(address, 0x8000);
                reached_code = true;
                break;
            }
            let status = machine.tape().status();
            if status.block_index == 5
                && status.phase == Phase::Data
                && status.byte_index > 256
                && status.byte_index < 4096
            {
                let prefix: Vec<u8> = (0..128).map(|i| machine.peek(0x4000 + i)).collect();
                let tail: Vec<u8> = (0..64).map(|i| machine.peek(0x57C0 + i)).collect();
                partial |= prefix == screen[..128] && tail != screen[6080..6144];
                let colors: BTreeSet<_> = (48..240)
                    .map(|y| machine.framebuffer().pixel(0, y).unwrap())
                    .collect();
                stripes |= colors.len() >= 2;
            }
            machine.take_speaker_events();
        }
        assert!(
            reached_code,
            "{mode:?} timed out: PC={:04X}, tape={:?}, output={output}",
            machine.regs().pc,
            machine.tape().status()
        );
        let loaded: Vec<u8> = (0..6912).map(|i| machine.peek(0x4000 + i)).collect();
        assert_eq!(loaded, screen, "{mode:?} SCREEN$ at completion-code entry");
        let elapsed = machine.tstates() - start;
        if mode == LoadMode::Realtime {
            realtime_elapsed = Some(elapsed);
        } else if mode == LoadMode::Accelerated {
            assert_eq!(
                Some(elapsed),
                realtime_elapsed,
                "acceleration must not change emulated timing"
            );
        }
        if mode == LoadMode::Instant {
            assert!(
                elapsed < full_duration / 4,
                "instant must assist all blocks, not merely finish before the unused final pause"
            );
            assert_eq!(machine.tape().status().transport, Transport::EndOfTape);
        } else {
            assert!(
                partial,
                "{mode:?} never rendered an intermediate partial SCREEN$"
            );
            assert!(
                stripes,
                "{mode:?} never rendered real multicolor border stripes"
            );
        }
        machine.remove_breakpoint(entry);
        let completion_deadline = machine.tstates() + 3_500_000;
        while !output.contains("M7 TAPE OK") && machine.tstates() < completion_deadline {
            assert_eq!(frame_collect(&mut machine, &mut output), None);
        }
        assert_eq!(
            machine.peek(0xA000),
            0xA7,
            "authored code must actually execute"
        );
        assert!(
            output.contains("M7 TAPE OK"),
            "{mode:?} no executed completion output: {output}"
        );
        eprintln!("{mode:?}: completion, exact screen, partial={partial}, stripes={stripes}; {elapsed} T-states / {full_duration} full-pulse T-states");
    }
}

#[test]
#[ignore = "boots the licensed ROM, pulse-loads the local z80test 1.2a z80doc.tap and runs its CPU oracle"]
fn z80doc_tape_reports_executed_success_in_the_machine() {
    let path = root().join("testdata").join("z80test").join("z80doc.tap");
    let bytes =
        fs::read(&path).unwrap_or_else(|error| panic!("oracle tape {}: {error}", path.display()));
    let tape = tap::read(&bytes).unwrap();
    let mut machine = boot();
    machine.tape_mut().set_mode(LoadMode::Accelerated).unwrap();
    machine.tape_mut().insert(tape);
    machine.add_pc_breakpoint(0x0010).unwrap();
    enter_load(&mut machine);
    machine.tape_mut().play().unwrap();
    let start = machine.tstates();
    let deadline = start + 10_000_000_000;
    let mut output = String::new();
    let mut scroll_prompts = 0;
    let mut key_frames = 0;
    while machine.tstates() < deadline {
        assert_eq!(frame_collect(&mut machine, &mut output), None);
        machine.take_speaker_events();
        if key_frames > 0 {
            key_frames -= 1;
            if key_frames == 0 {
                machine.key(Key::Y, false);
            }
        }
        let prompts = output.matches("scroll?").count();
        if prompts > scroll_prompts {
            scroll_prompts = prompts;
            machine.key(Key::Y, true);
            key_frames = 5;
            eprintln!(
                "z80doc: answering scroll prompt {prompts} at {} T-states",
                machine.tstates() - start
            );
        }
        assert!(
            !output.contains("FAILED"),
            "z80doc oracle failure:\n{output}"
        );
        if output.contains("Result: all tests passed.") {
            assert!(
                output.contains("Z80 doc test"),
                "missing executed suite banner:\n{output}"
            );
            eprintln!("Z80 doc test\nResult: all tests passed.\n{} emulated T-states including real TAP/ROM loading",
                machine.tstates() - start);
            return;
        }
    }
    panic!(
        "z80doc bounded timeout: PC={:04X}, tape={:?}\n{output}",
        machine.regs().pc,
        machine.tape().status()
    );
}
