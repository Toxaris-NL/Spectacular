use spectacular_core::{
    debugger::DebuggerFrameResult,
    keyboard::Key,
    machine::Machine,
    memory::ROM_SIZE,
    tape::{LoadMode, Phase, Transport},
};
use spectacular_formats::tap;

fn machine_with_tape() -> Machine {
    let mut machine = Machine::new([0; ROM_SIZE]);
    machine
        .tape_mut()
        .insert(tap::read(&[3, 0, 0xFF, 0x42, 0xBD]).unwrap());
    machine.tape_mut().play().unwrap();
    machine
}

fn input(machine: &mut Machine, low_port: u8) -> u8 {
    machine.poke(0x8000, 0xDB).unwrap();
    machine.poke(0x8001, low_port).unwrap();
    let mut regs = machine.regs();
    regs.pc = 0x8000;
    regs.af = 0xFC00;
    machine.set_regs(&regs).unwrap();
    machine.step();
    machine.regs().af.to_be_bytes()[0]
}

#[test]
fn cpu_input_samples_ear_at_the_bus_access_and_combines_keyboard_rows() {
    let mut machine = machine_with_tape();
    machine.key(Key::Z, true);
    machine.key(Key::A, true);
    for _ in 0..540 {
        machine.step();
    }
    assert_eq!(machine.tstates(), 2160);
    assert_eq!(input(&mut machine, 0xFE), 0xBC);
    assert!(machine.tape().ear());
    assert_eq!(input(&mut machine, 0xFE), 0xFC);
    assert_eq!(input(&mut machine, 0xFF), 0xFF);
    machine.tape_mut().stop();
    assert_eq!(input(&mut machine, 0xFE), 0xBC);
    assert_eq!(input(&mut Machine::new([0; ROM_SIZE]), 0xFE), 0xBF);
}

#[test]
fn memory_internal_and_io_cycles_advance_tape_in_both_execution_paths() {
    for debugging in [false, true] {
        let mut machine = machine_with_tape();
        for (offset, byte) in [0x21, 0, 0x90, 0x36, 0x42, 0x34, 0xDB, 0xFE]
            .into_iter()
            .enumerate()
        {
            machine.poke(0x8000 + offset as u16, byte).unwrap();
        }

        let mut regs = machine.regs();
        regs.pc = 0x8000;
        machine.set_regs(&regs).unwrap();
        for expected in [10, 20, 31, 42] {
            if debugging {
                assert_eq!(machine.debugger_step(), None);
            } else {
                machine.step();
            }
            assert_eq!(machine.tstates(), expected);
            assert_eq!(machine.tape().status().elapsed_tstates, expected);
        }
        let before = machine.tape().clone();
        machine.peek(0x9000);
        machine.poke(0x9000, 7).unwrap();
        machine.disassemble_at(0x8000).unwrap();
        machine.snapshot();
        assert_eq!(
            machine.run_debugger_frame_batch(0),
            DebuggerFrameResult::BatchLimitReached { steps_executed: 0 }
        );
        assert_eq!(machine.tape(), &before);
        machine.tape_mut().stop();
        let stopped = machine.tape().clone();
        machine.run_frame();
        assert_eq!(machine.tape(), &stopped);
    }
}

#[test]
fn snapshot_capture_is_nonmutating_and_only_successful_restore_rewinds_tape() {
    let mut machine = machine_with_tape();
    machine.tape_mut().stop();
    machine.tape_mut().set_mode(LoadMode::Instant).unwrap();
    machine.tape_mut().play().unwrap();
    let mut regs = machine.regs();
    regs.sp = 0xFF00;
    machine.set_regs(&regs).unwrap();
    for _ in 0..600 {
        machine.step();
    }
    let before = machine.clone();
    let mut snapshot = machine.snapshot();
    spectacular_formats::sna::write(&snapshot).unwrap();
    spectacular_formats::z80::write(&snapshot).unwrap();
    assert_eq!(machine, before);
    snapshot.regs.im = 3;
    assert!(machine.restore_snapshot(&snapshot).is_err());
    assert_eq!(machine, before);
    snapshot.regs.im = 0;
    machine.restore_snapshot(&snapshot).unwrap();
    assert_eq!(machine.tape().blocks(), before.tape().blocks());
    let status = machine.tape().status();
    assert_eq!(status.mode, LoadMode::Instant);
    assert_eq!(status.transport, Transport::Stopped);
    assert_eq!(status.phase, Phase::Pilot);
    assert_eq!(
        (
            status.block_index,
            status.byte_index,
            status.elapsed_tstates
        ),
        (0, 0, 0)
    );
    assert!(!machine.tape().ear());
}
