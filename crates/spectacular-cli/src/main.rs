use clap::{Args, Parser, Subcommand};
use spectacular_control::{config::AppConfig, rom::load_48k_rom, screenshot::write_png};
#[cfg(test)]
use spectacular_core::memory::ROM_SIZE;
use spectacular_core::{input_queue::InputError, machine::Machine};
#[cfg(test)]
use std::path::Path;
use std::{error::Error, io, path::PathBuf};

#[derive(Debug, Parser)]
#[command(name = "spectacular", version)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Run the 48K machine without opening a window.
    Run(RunOptions),
}

#[derive(Debug, Args)]
struct RunOptions {
    /// Override the configured ROM image.
    #[arg(long)]
    rom: Option<PathBuf>,
    /// Text to enter through the Spectrum keyboard (`\n` sends ENTER).
    #[arg(long = "type", value_name = "TEXT")]
    type_text: Option<String>,
    /// Number of 48K frames to execute.
    #[arg(long, default_value_t = 200)]
    frames: u64,
    /// Path for the final PNG screenshot.
    #[arg(long)]
    screenshot: PathBuf,
}

fn main() -> Result<(), Box<dyn Error>> {
    match Cli::parse().command {
        Action::Run(options) => run(options),
    }
}

fn run(options: RunOptions) -> Result<(), Box<dyn Error>> {
    let config_path = if options.rom.is_some() {
        None
    } else {
        AppConfig::find_config_file()?
    };
    let rom = load_48k_rom(config_path.as_deref(), options.rom.as_deref())?;
    let mut machine = Machine::new(rom);
    let mut type_text = options.type_text.as_deref().map(decode_newline_escapes);
    for _ in 0..options.frames {
        queue_script_when_ready(&mut machine, &mut type_text)?;
        machine.run_frame();
    }
    if type_text.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "ROM did not request keyboard input within {} frames",
                options.frames
            ),
        )
        .into());
    }
    write_png(&options.screenshot, machine.framebuffer())?;
    Ok(())
}

fn queue_script_when_ready(
    machine: &mut Machine,
    type_text: &mut Option<String>,
) -> Result<bool, InputError> {
    if !machine.key_request_pending() {
        return Ok(false);
    }
    if let Some(text) = type_text.take() {
        machine.type_text(&text)?;
        return Ok(true);
    }
    Ok(false)
}

fn decode_newline_escapes(text: &str) -> String {
    text.replace("\\n", "\n")
}

#[cfg(test)]
fn run_frames(rom: [u8; ROM_SIZE], frames: u64) -> Machine {
    let mut machine = Machine::new(rom);
    for _ in 0..frames {
        machine.run_frame();
    }
    machine
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use spectacular_core::TSTATES_PER_FRAME_48K;
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
    };

    static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("spectacular-cli-test-{}-{id}", std::process::id()));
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
    fn run_command_accepts_rom_frame_count_and_screenshot_options() {
        let cli = Cli::try_parse_from([
            "spectacular",
            "run",
            "--rom",
            "basic.rom",
            "--type",
            "10 PRINT \"HI\"\\nRUN\\n",
            "--frames",
            "3",
            "--screenshot",
            "screen.png",
        ])
        .expect("parse run command");

        let Action::Run(options) = cli.command;
        assert_eq!(options.rom.as_deref(), Some(Path::new("basic.rom")));
        assert_eq!(
            options.type_text.as_deref(),
            Some("10 PRINT \"HI\"\\nRUN\\n")
        );
        assert_eq!(options.frames, 3);
        assert_eq!(options.screenshot, PathBuf::from("screen.png"));
    }

    #[test]
    fn decodes_literal_newline_escapes_for_enter() {
        assert_eq!(
            decode_newline_escapes("10 PRINT \"HI\"\\nRUN\\n"),
            "10 PRINT \"HI\"\nRUN\n"
        );
    }

    #[test]
    fn waits_for_the_rom_key_request_before_queueing_scripted_input() {
        let mut rom = [0; ROM_SIZE];
        rom[..3].copy_from_slice(&[0xC3, 0xA8, 0x10]);
        let mut machine = Machine::new(rom);
        let mut type_text = Some("A".to_owned());

        assert!(!queue_script_when_ready(&mut machine, &mut type_text).unwrap());
        assert!(type_text.is_some());

        machine.step();
        assert!(!machine.key_request_pending());
        machine.step();
        assert!(queue_script_when_ready(&mut machine, &mut type_text).unwrap());
        assert!(type_text.is_none());
    }

    #[test]
    fn executes_a_frame_and_writes_a_png_without_a_window() {
        let output_directory = TestDirectory::new();
        let screenshot_path = output_directory.0.join("screen.png");
        let mut rom = [0; ROM_SIZE];
        rom[..5].copy_from_slice(&[0x3E, 0x04, 0xD3, 0xFE, 0x76]);

        let machine = run_frames(rom, 1);
        write_png(&screenshot_path, machine.framebuffer()).expect("write PNG");

        assert!(machine.tstates() >= u64::from(TSTATES_PER_FRAME_48K));
        assert_eq!(machine.framebuffer().pixel(0, 0), Some([0, 0xD7, 0]));
        let png = fs::read(&screenshot_path).expect("read PNG");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1A\n");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 352);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 296);
    }
}
