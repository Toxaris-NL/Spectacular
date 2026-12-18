use spectacular_core::{
    debugger::{AccessKind, DebuggerFrameResult, DebuggerRunResult, StopReason},
    keyboard::Key,
    machine::Machine,
    memory::ROM_SIZE,
    tape::{LoadMode, Phase, Transport},
    z80::flag,
};
use spectacular_formats::tap;
use std::{fs, path::Path};

fn reference_rom() -> [u8; ROM_SIZE] {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("roms")
        .join("spec48.rom");
    fs::read(&path)
        .unwrap_or_else(|error| panic!("licensed reference ROM {}: {error}", path.display()))
        .try_into()
        .expect("reference ROM must be exactly 16 KiB")
}

fn loader_call(rom: [u8; ROM_SIZE], mode: LoadMode, verify: bool, play: bool) -> Machine {
    let mut machine = Machine::new(rom);
    machine.tape_mut().set_mode(mode).unwrap();
    machine
        .tape_mut()
        .insert(tap::read(&[5, 0, 0xFF, 0x12, 0xA5, 0x5A, 0x12, 2, 0, 0xFF, 0xFF]).unwrap());
    for (offset, byte) in [0xCD, 0x56, 0x05].into_iter().enumerate() {
        machine.poke(0x8000 + offset as u16, byte).unwrap();
    }
    if verify {
        for (offset, byte) in [0x12, 0xA5, 0x5A].into_iter().enumerate() {
            machine.poke(0x9000 + offset as u16, byte).unwrap();
        }
    }
    machine.poke(0x5C48, 5 << 3).unwrap();
    let mut regs = machine.regs();
    regs.pc = 0x8000;
    regs.sp = 0xFF00;
    regs.ix = 0x9000;
    regs.de = 3;
    regs.af = if verify { 0xFF00 } else { 0xFF01 };
    machine.set_regs(&regs).unwrap();
    if play {
        machine.tape_mut().play().unwrap();
    }
    machine
}

fn wait_point(machine: &mut Machine) {
    for _ in 0..40 {
        if machine.regs().pc == 0x056B {
            let sp = machine.regs().sp;
            assert_eq!([machine.peek(sp), machine.peek(sp + 1)], [0x3F, 0x05]);
            assert_ne!(machine.regs().af & u16::from(flag::Z), 0);
            return;
        }
        machine.step();
    }
    panic!("ROM did not reach its verified post-setup wait point");
}

fn return_to_caller(machine: &mut Machine) {
    let mut run = machine.begin_run_until(0x8003);
    let deadline = machine.tstates() + 12_000_000;
    while machine.tstates() < deadline {
        match machine.run_debugger_batch(&mut run, 256) {
            DebuggerRunResult::Stopped(StopReason::RunUntilReached { address: 0x8003 }) => return,
            DebuggerRunResult::BatchLimitReached { .. } => {}
            other => panic!("unexpected loader stop: {other:?}"),
        }
    }
    panic!(
        "loader timed out: PC={:04X}, tape={:?}",
        machine.regs().pc,
        machine.tape().status()
    );
}

#[test]
#[ignore = "requires locally licensed roms/spec48.rom"]
fn instant_load_and_verify_match_real_rom_results_before_or_after_play() {
    let rom = reference_rom();
    assert_eq!(&rom[0x0556..0x055A], &[0x14, 0x08, 0x15, 0xF3]);
    assert_eq!(&rom[0x056B..0x0571], &[0xC0, 0xCD, 0xE7, 0x05, 0x30, 0xFA]);
    assert_eq!(&rom[0x05DF..0x05E3], &[0x7C, 0xFE, 1, 0xC9]);
    for verify in [false, true] {
        let mut pulse = loader_call(rom, LoadMode::Realtime, verify, true);
        return_to_caller(&mut pulse);
        for early_play in [false, true] {
            let mut instant = loader_call(rom, LoadMode::Instant, verify, early_play);
            wait_point(&mut instant);
            if !early_play {
                instant.tape_mut().play().unwrap();
            }
            let start = instant.tstates();
            return_to_caller(&mut instant);
            assert!(
                instant.tstates() - start < 1000,
                "instant must actually assist, not pulse-load"
            );
            for machine in [&pulse, &instant] {
                let regs = machine.regs();
                assert_eq!(
                    (regs.pc, regs.sp, regs.ix, regs.de),
                    (0x8003, 0xFF00, 0x9003, 0)
                );
                assert_eq!(regs.af & 1, 1);
                assert!(regs.iff1 && regs.iff2);
                assert_eq!(machine.snapshot().border, 5);
                assert_eq!(
                    (
                        machine.peek(0x9000),
                        machine.peek(0x9001),
                        machine.peek(0x9002)
                    ),
                    (0x12, 0xA5, 0x5A)
                );
            }
            assert_eq!(instant.tape().status().block_index, 1);
            assert_eq!(instant.tape().status().phase, Phase::Pilot);
            assert_eq!(instant.tape().status().transport, Transport::Playing);
        }
    }
}

#[test]
fn unknown_rom_at_the_wait_address_does_not_consume_or_copy_a_block() {
    let mut machine = loader_call([0; ROM_SIZE], LoadMode::Instant, false, true);
    let mut regs = machine.regs();
    regs.pc = 0x056B;
    regs.af = u16::from(flag::Z);
    regs.af_ = 0xFF01;
    machine.set_regs(&regs).unwrap();
    machine.poke(0xFF00, 0x3F).unwrap();
    machine.poke(0xFF01, 0x05).unwrap();
    let mut run = machine.begin_run_until(0x8003);
    machine.run_debugger_batch(&mut run, 1);
    assert_eq!(machine.regs().pc, 0x056C);
    assert_eq!(machine.peek(0x9000), 0);
    assert_eq!(machine.tape().status().elapsed_tstates, 4);
    assert_eq!(machine.tape().status().block_index, 0);
}

#[test]
#[ignore = "requires locally licensed roms/spec48.rom"]
fn modified_rom_break_and_stopped_tape_decline_instant_without_transfer() {
    for scenario in 0..3 {
        let mut rom = reference_rom();
        if scenario == 0 {
            rom[0x3FFF] ^= 1;
        }
        let mut machine = loader_call(rom, LoadMode::Instant, false, false);
        wait_point(&mut machine);
        if scenario != 2 {
            machine.tape_mut().play().unwrap();
        }
        if scenario == 1 {
            machine.key(Key::Space, true);
        }
        let before = machine.tape().status().elapsed_tstates;
        let mut run = machine.begin_run_until(0x8003);
        machine.run_debugger_batch(&mut run, 1);
        assert_eq!(machine.regs().pc, 0x056C);
        assert_eq!(machine.peek(0x9000), 0);
        assert_eq!(machine.regs().ix, 0x9000);
        assert_eq!(machine.tape().status().block_index, 0);
        assert_eq!(
            machine.tape().status().elapsed_tstates,
            before + if scenario == 2 { 0 } else { 5 }
        );
    }
}

#[test]
#[ignore = "requires locally licensed roms/spec48.rom"]
fn ineligible_instant_transfers_follow_the_same_real_rom_failure_path() {
    for scenario in 0..6 {
        let mut instant = loader_call(reference_rom(), LoadMode::Instant, false, false);
        wait_point(&mut instant);
        let mut regs = instant.regs();
        match scenario {
            0 => regs.af_ = 0x0001,
            1 => {
                instant
                    .tape_mut()
                    .insert(tap::read(&[5, 0, 0xFF, 0x12, 0xA5, 0x5A, 0]).unwrap());
            }
            2 => regs.de = 2,
            3 => regs.af_ = 0xFF00,
            4 => regs.ix = 0x3FFF,
            5 => regs.ix = 0xFFFE,
            _ => unreachable!(),
        }
        instant.set_regs(&regs).unwrap();
        let mut pulse = instant.clone();
        pulse.tape_mut().set_mode(LoadMode::Realtime).unwrap();
        instant.tape_mut().play().unwrap();
        pulse.tape_mut().play().unwrap();
        return_to_caller(&mut instant);
        return_to_caller(&mut pulse);
        assert_eq!(instant.regs(), pulse.regs(), "scenario {scenario}");
        assert_eq!(instant.snapshot(), pulse.snapshot(), "scenario {scenario}");
        assert_eq!(instant.tstates(), pulse.tstates(), "scenario {scenario}");
        instant.tape_mut().stop();
        pulse.tape_mut().stop();
        pulse.tape_mut().set_mode(LoadMode::Instant).unwrap();
        assert_eq!(instant.tape(), pulse.tape(), "scenario {scenario}");
    }
}

#[test]
#[ignore = "requires locally licensed roms/spec48.rom"]
fn debugger_stops_and_interrupts_precede_assistance_and_observation_uses_real_steps() {
    for scenario in 0..5 {
        let mut machine = loader_call(reference_rom(), LoadMode::Instant, false, false);
        wait_point(&mut machine);
        machine.tape_mut().play().unwrap();
        match scenario {
            0 => machine.step(),
            1 => assert_eq!(machine.debugger_step(), None),
            2 => {
                let mut run = machine.begin_step_over().unwrap();
                machine.run_debugger_batch(&mut run, 1);
            }
            3 => {
                machine.set_trace_capacity(Some(4)).unwrap();
                let mut run = machine.begin_run_until(0x8003);
                machine.run_debugger_batch(&mut run, 1);
                assert_eq!(machine.trace_entries()[0].address, 0x056B);
                assert_eq!(machine.trace_entries()[0].bytes, [0xC0]);
            }
            4 => {
                machine
                    .add_watchpoint(AccessKind::MemoryRead, 0x056B)
                    .unwrap();
                let result = machine.run_debugger_frame_batch(1);
                assert!(matches!(
                    result,
                    DebuggerFrameResult::Stopped(StopReason::Watchpoint {
                        kind: AccessKind::MemoryRead,
                        address: 0x056B,
                        value: 0xC0,
                        ..
                    })
                ));
            }
            _ => unreachable!(),
        }
        assert_eq!(machine.regs().pc, 0x056C, "scenario {scenario}");
        assert_eq!(machine.peek(0x9000), 0);
        assert_eq!(machine.tape().status().block_index, 0);
    }

    let mut machine = loader_call(reference_rom(), LoadMode::Instant, false, true);
    let entry = machine.add_pc_breakpoint(0x0556).unwrap();
    assert!(matches!(
        machine.run_debugger_frame_batch(256),
        DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
            address: 0x0556,
            ..
        })
    ));
    assert_eq!(machine.peek(0x9000), 0);
    machine.remove_breakpoint(entry);
    wait_point(&mut machine);
    let wait = machine.add_pc_breakpoint(0x056B).unwrap();
    let at_wait = machine.tape().clone();
    assert!(matches!(
        machine.run_debugger_frame_batch(256),
        DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
            address: 0x056B,
            ..
        })
    ));
    assert_eq!(machine.tape(), &at_wait);
    machine.remove_breakpoint(wait);
    machine.add_pc_breakpoint(0x05E2).unwrap();
    assert!(matches!(
        machine.run_debugger_frame_batch(256),
        DebuggerFrameResult::Stopped(StopReason::ProgramCounterBreakpoint {
            address: 0x05E2,
            ..
        })
    ));
    assert_eq!(machine.peek(0x9000), 0x12);

    let mut interrupted = loader_call(reference_rom(), LoadMode::Instant, false, false);
    wait_point(&mut interrupted);
    let mut snapshot = interrupted.snapshot();
    snapshot.frame_phase = Some(0);
    snapshot.regs.iff1 = true;
    snapshot.regs.iff2 = true;
    snapshot.regs.im = 1;
    interrupted.restore_snapshot(&snapshot).unwrap();
    interrupted.tape_mut().play().unwrap();
    interrupted.run_debugger_frame_batch(1);
    assert_eq!(interrupted.regs().pc, 0x0038);
    assert_eq!(interrupted.peek(0x9000), 0);
    assert_eq!(interrupted.tape().status().elapsed_tstates, 13);
}
