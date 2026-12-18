//! Client-side loading and validation of the configured 48K ROM.

use crate::config::{AppConfig, ConfigError};
use spectacular_core::memory::ROM_SIZE;
use std::{
    error::Error,
    fmt,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

const DEFAULT_ROM_PATH: &str = "roms/spec48.rom";

/// A ROM configuration, file access, or 16 KiB validation failure.
#[derive(Debug)]
pub enum RomLoadError {
    ConfigRead {
        path: PathBuf,
        source: io::Error,
    },
    ConfigParse {
        path: PathBuf,
        source: toml::de::Error,
    },
    RomRead {
        path: PathBuf,
        source: io::Error,
    },
    InvalidRomSize {
        path: PathBuf,
        actual_size: usize,
        is_at_least: bool,
    },
}

impl fmt::Display for RomLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfigRead { path, source } => {
                write!(
                    formatter,
                    "could not read config {}: {source}",
                    path.display()
                )
            }
            Self::ConfigParse { path, source } => {
                write!(
                    formatter,
                    "could not parse config {}: {source}",
                    path.display()
                )
            }
            Self::RomRead { path, source } => {
                write!(formatter, "could not read ROM {}: {source}", path.display())
            }
            Self::InvalidRomSize {
                path,
                actual_size,
                is_at_least,
            } => {
                if *is_at_least {
                    write!(
                        formatter,
                        "ROM {} must be exactly {ROM_SIZE} bytes; it is at least {actual_size} bytes",
                        path.display()
                    )
                } else {
                    write!(
                        formatter,
                        "ROM {} must be exactly {ROM_SIZE} bytes; it is {actual_size} bytes",
                        path.display()
                    )
                }
            }
        }
    }
}

impl Error for RomLoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ConfigRead { source, .. } | Self::RomRead { source, .. } => Some(source),
            Self::ConfigParse { source, .. } => Some(source),
            Self::InvalidRomSize { .. } => None,
        }
    }
}

/// Loads a 16 KiB ROM, using `--rom`'s path before the configured `[rom].rom48`.
///
/// Relative configured ROM paths are resolved beside the config file. Without a config file,
/// the default path is `roms/spec48.rom`, relative to the current working directory.
pub fn load_48k_rom(
    config_path: Option<&Path>,
    rom_override: Option<&Path>,
) -> Result<[u8; ROM_SIZE], RomLoadError> {
    let path = if let Some(override_path) = rom_override {
        override_path.to_path_buf()
    } else if let Some(config_path) = config_path {
        let config = AppConfig::load(config_path).map_err(|error| match error {
            ConfigError::Read { path, source } => RomLoadError::ConfigRead { path, source },
            ConfigError::Parse { path, source } => RomLoadError::ConfigParse { path, source },
        })?;
        let configured_path = config
            .rom
            .rom48
            .unwrap_or_else(|| PathBuf::from(DEFAULT_ROM_PATH));
        config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(configured_path)
    } else {
        PathBuf::from(DEFAULT_ROM_PATH)
    };

    read_rom(&path)
}

fn read_rom(path: &Path) -> Result<[u8; ROM_SIZE], RomLoadError> {
    let file = File::open(path).map_err(|source| RomLoadError::RomRead {
        path: path.to_path_buf(),
        source,
    })?;
    let max_read = u64::try_from(ROM_SIZE + 1).expect("ROM size fits in u64");
    let mut bytes = Vec::with_capacity(ROM_SIZE + 1);
    file.take(max_read)
        .read_to_end(&mut bytes)
        .map_err(|source| RomLoadError::RomRead {
            path: path.to_path_buf(),
            source,
        })?;

    if bytes.len() != ROM_SIZE {
        return Err(RomLoadError::InvalidRomSize {
            path: path.to_path_buf(),
            actual_size: bytes.len(),
            is_at_least: bytes.len() > ROM_SIZE,
        });
    }

    let mut rom = [0; ROM_SIZE];
    rom.copy_from_slice(&bytes);
    Ok(rom)
}

#[cfg(test)]
mod tests {
    use super::*;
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
                .join(format!("spectacular-rom-test-{}-{id}", std::process::id()));
            fs::create_dir(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("remove test directory");
        }
    }

    fn write_rom(path: &Path, marker: u8, size: usize) {
        let mut bytes = vec![0; size];
        if let Some(first) = bytes.first_mut() {
            *first = marker;
        }
        fs::write(path, bytes).expect("write test ROM");
    }

    #[test]
    fn loads_the_rom_selected_in_configuration_relative_to_the_config() {
        let directory = TestDirectory::new();
        let rom_path = directory.0.join("configured.rom");
        write_rom(&rom_path, 0x42, ROM_SIZE);
        let config_path = directory.0.join("spectacular.toml");
        fs::write(&config_path, "[rom]\nrom48 = \"configured.rom\"\n").expect("write test config");

        let rom = load_48k_rom(Some(&config_path), None).expect("load configured ROM");

        assert_eq!(rom[0], 0x42);
    }

    #[test]
    fn command_line_rom_override_takes_precedence_over_configuration() {
        let directory = TestDirectory::new();
        let configured_path = directory.0.join("configured.rom");
        let override_path = directory.0.join("override.rom");
        write_rom(&configured_path, 0x42, ROM_SIZE);
        write_rom(&override_path, 0x99, ROM_SIZE);
        let config_path = directory.0.join("spectacular.toml");
        fs::write(&config_path, "[rom]\nrom48 = \"configured.rom\"\n").expect("write test config");

        let rom =
            load_48k_rom(Some(&config_path), Some(&override_path)).expect("load overridden ROM");

        assert_eq!(rom[0], 0x99);
    }

    #[test]
    fn rejects_rom_sizes_below_and_above_16_kib_with_path_context() {
        let directory = TestDirectory::new();
        for size in [ROM_SIZE - 1, ROM_SIZE + 1] {
            let path = directory.0.join(format!("invalid-{size}.rom"));
            write_rom(&path, 0, size);

            let error = load_48k_rom(None, Some(&path)).expect_err("reject invalid ROM size");

            assert!(error.to_string().contains(&path.display().to_string()));
            assert!(error.to_string().contains("exactly 16384 bytes"));
        }
    }

    #[test]
    fn reports_the_path_when_the_rom_is_missing() {
        let directory = TestDirectory::new();
        let path = directory.0.join("missing.rom");

        let error = load_48k_rom(None, Some(&path)).expect_err("reject missing ROM");

        assert!(error.to_string().contains(&path.display().to_string()));
    }
}
