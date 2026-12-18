use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "spectacular-cli-integration-{}-{id}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create test directory");
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove test directory");
    }
}

#[test]
fn run_command_writes_a_headless_png() {
    let directory = TestDirectory::new();
    let rom_path = directory.0.join("synthetic.rom");
    let screenshot_path = directory.0.join("out.png");
    let mut rom = vec![0; 16_384];
    rom[..5].copy_from_slice(&[0x3E, 0x04, 0xD3, 0xFE, 0x76]);
    fs::write(&rom_path, rom).expect("write synthetic ROM");
    fs::write(directory.0.join("spectacular.toml"), "invalid = [").expect("write ignored config");

    let output = Command::new(env!("CARGO_BIN_EXE_spectacular"))
        .args([
            "run",
            "--rom",
            "synthetic.rom",
            "--frames",
            "1",
            "--screenshot",
            "out.png",
        ])
        .current_dir(&directory.0)
        .output()
        .expect("run CLI");

    assert!(
        output.status.success(),
        "CLI failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let png = fs::read(screenshot_path).expect("read screenshot");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1A\n");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 352);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 296);
}

#[test]
#[ignore = "requires the locally supplied, licensed ROM at roms/spec48.rom"]
fn licensed_rom_typed_basic_screenshot_is_reproducible() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("resolve workspace root");
    let directory = TestDirectory::new();
    let rom_path = root.join("roms").join("spec48.rom");
    let first_screenshot = directory.0.join("first.png");
    let second_screenshot = directory.0.join("second.png");

    for screenshot_path in [&first_screenshot, &second_screenshot] {
        let output = Command::new(env!("CARGO_BIN_EXE_spectacular"))
            .args([
                "run",
                "--type",
                "10 PRINT \"HI\"\\nRUN\\n",
                "--frames",
                "300",
            ])
            .arg("--rom")
            .arg(&rom_path)
            .arg("--screenshot")
            .arg(screenshot_path)
            .current_dir(&root)
            .output()
            .expect("run scripted BASIC command");

        assert!(
            output.status.success(),
            "CLI failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let first = fs::read(first_screenshot).expect("read first screenshot");
    let second = fs::read(second_screenshot).expect("read second screenshot");
    assert_eq!(&first[..8], b"\x89PNG\r\n\x1A\n");
    assert_eq!(
        first.as_slice(),
        include_bytes!("golden/typed_basic.png").as_slice(),
        "typed BASIC screenshot differs from the pixel-exact reference"
    );
    assert_eq!(first, second, "identical runs must produce identical PNGs");
}

#[test]
#[ignore = "requires the locally supplied, licensed ROM at roms/spec48.rom"]
fn licensed_rom_boot_screen_matches_the_golden_png() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("resolve workspace root");
    let directory = TestDirectory::new();
    let screenshot_path = directory.0.join("boot.png");
    let rom_path = root.join("roms").join("spec48.rom");

    let output = Command::new(env!("CARGO_BIN_EXE_spectacular"))
        .args(["run", "--frames", "200", "--rom"])
        .arg(&rom_path)
        .arg("--screenshot")
        .arg(&screenshot_path)
        .current_dir(root)
        .output()
        .expect("run boot-screen golden test");

    assert!(
        output.status.success(),
        "CLI failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = fs::read(screenshot_path).expect("read generated boot screenshot");
    assert_eq!(
        actual.as_slice(),
        include_bytes!("golden/boot.png").as_slice(),
        "licensed ROM boot screen differs from the pixel-exact reference"
    );
}
