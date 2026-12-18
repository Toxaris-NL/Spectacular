use spectacular_control::session::{
    read_tape_file, Command, CommandError, Reply, Session, TapeFileError, TapeInfo,
};
use spectacular_core::{
    formats::tap::{self, MAX_TAP_SIZE},
    memory::ROM_SIZE,
    tape::{LoadMode, Phase, TapeError, Transport},
};
use std::{
    fs, thread,
    time::{Duration, Instant},
};

fn info(session: &Session) -> TapeInfo {
    match session.command(Command::GetTape).unwrap() {
        Reply::Tape(info) => info,
        other => panic!("expected tape metadata, got {other:?}"),
    }
}

fn insert(session: &Session) {
    session
        .command(Command::InsertTape(
            tap::read(&[3, 0, 0xFF, 0x42, 0xBD, 2, 0, 0x55, 0]).unwrap(),
        ))
        .unwrap();
}

#[test]
fn transport_commands_publish_coherent_metadata_without_resuming_cpu() {
    let session = Session::spawn([0; ROM_SIZE]).unwrap();
    assert_eq!(
        session.command(Command::PlayTape),
        Err(CommandError::Tape(TapeError::NoTape))
    );
    let before = session.command(Command::CaptureSnapshot).unwrap();
    insert(&session);
    let initial = info(&session);
    assert_eq!(initial.status.transport, Transport::Stopped);
    assert_eq!(initial.status.mode, LoadMode::Accelerated);
    assert_eq!(initial.blocks.len(), 2);
    assert_eq!(
        (initial.blocks[0].flag, initial.blocks[0].raw_length),
        (0xFF, 3)
    );
    assert!(initial.blocks[0].checksum_valid);
    assert!(!initial.blocks[1].checksum_valid);
    assert_eq!(session.command(Command::CaptureSnapshot).unwrap(), before);
    session.command(Command::PlayTape).unwrap();
    assert!(!session.snapshot().unwrap().running);
    let playing = info(&session);
    assert_eq!(playing.status.elapsed_tstates, 0);
    assert_eq!(session.snapshot().unwrap().tape, playing.status);
    assert_eq!(
        session.command(Command::SetTapeMode(LoadMode::Realtime)),
        Err(CommandError::Tape(TapeError::Playing))
    );
    assert_eq!(
        session.command(Command::SelectTapeBlock { index: 2 }),
        Err(CommandError::Tape(TapeError::InvalidBlock(2)))
    );
    assert_eq!(info(&session), playing);
    session.run_frame().unwrap();
    assert!(info(&session).status.elapsed_tstates >= 69_888);
    session.command(Command::StopTape).unwrap();
    let stopped = info(&session);
    session.run_frame().unwrap();
    assert_eq!(info(&session), stopped);
    session
        .command(Command::SelectTapeBlock { index: 1 })
        .unwrap();
    assert_eq!(info(&session).status.block_index, 1);
    session.command(Command::RewindTape).unwrap();
    assert_eq!(info(&session), initial);
    session
        .command(Command::SetTapeMode(LoadMode::Instant))
        .unwrap();
    session.command(Command::PlayTape).unwrap();
    session.run_frame().unwrap();
    let Reply::Snapshot(snapshot) = session.command(Command::CaptureSnapshot).unwrap() else {
        panic!("snapshot")
    };
    let mut invalid = snapshot.clone();
    invalid.regs.im = 3;
    let before_invalid = info(&session);
    assert!(session.command(Command::RestoreSnapshot(invalid)).is_err());
    assert_eq!(info(&session), before_invalid);
    session.command(Command::RestoreSnapshot(snapshot)).unwrap();
    let restored = info(&session);
    assert_eq!(restored.blocks, initial.blocks);
    assert_eq!(restored.status.mode, LoadMode::Instant);
    assert_eq!(restored.status.transport, Transport::Stopped);
    assert_eq!(restored.status.phase, Phase::Pilot);
    assert_eq!(restored.status.elapsed_tstates, 0);
    assert!(!session.snapshot().unwrap().running);
    session.shutdown().unwrap();
}

#[test]
fn bounded_tap_file_import_is_transactional_and_reports_paths() {
    let session = Session::spawn([0; ROM_SIZE]).unwrap();
    insert(&session);
    let before = info(&session);
    let state = session.command(Command::CaptureSnapshot).unwrap();
    let path = std::env::temp_dir().join(format!("spectacular-tape-{}.tap", std::process::id()));
    fs::write(&path, [3, 0, 0xFF, 0x42, 0xBD]).unwrap();
    assert_eq!(read_tape_file(&path).unwrap().blocks().len(), 1);
    for malformed in [vec![0], vec![1, 0, 0], vec![3, 0, 0xFF]] {
        fs::write(&path, malformed).unwrap();
        let error = session.load_tape(&path).unwrap_err();
        assert!(matches!(error, TapeFileError::Format { .. }));
        assert!(error.to_string().contains(&path.display().to_string()));
        assert_eq!(info(&session), before);
    }
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len((MAX_TAP_SIZE + 1) as u64)
        .unwrap();
    assert!(matches!(
        session.load_tape(&path),
        Err(TapeFileError::Format { .. })
    ));
    fs::remove_file(&path).unwrap();
    let error = session.load_tape(&path).unwrap_err();
    assert!(matches!(error, TapeFileError::Io { .. }));
    assert!(error.to_string().contains(&path.display().to_string()));
    assert_eq!(info(&session), before);
    assert_eq!(session.command(Command::CaptureSnapshot).unwrap(), state);
    fs::write(&path, [2, 0, 0xAA, 0xAA]).unwrap();
    session.load_tape(&path).unwrap();
    assert_eq!(info(&session).blocks[0].flag, 0xAA);
    assert_eq!(info(&session).status.transport, Transport::Stopped);
    fs::remove_file(path).unwrap();
    session.shutdown().unwrap();
}

#[test]
fn accelerated_playback_publishes_frames_and_accepts_pause_and_shutdown() {
    let session = Session::spawn([0; ROM_SIZE]).unwrap();
    insert(&session);
    session.command(Command::PlayTape).unwrap();
    session.command(Command::Resume).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot().unwrap();
        if snapshot.frame_number >= 2 {
            assert_eq!(snapshot.tape.transport, Transport::Playing);
            assert!(snapshot.tape.elapsed_tstates > 0);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "accelerated worker did not publish frames"
        );
        thread::yield_now();
    }
    session.command(Command::Pause).unwrap();
    let paused = info(&session);
    assert!(!session.snapshot().unwrap().running);
    assert_eq!(info(&session), paused);
    session.command(Command::Resume).unwrap();
    session.shutdown().unwrap();
}
