//! Shared TOML configuration for control clients.

use serde::{de::Error as _, Deserialize, Deserializer};
use spectacular_core::keyboard::Key;
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
};

/// Application configuration shared by the GUI and command-line clients.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// ROM file settings.
    pub rom: RomConfig,
    /// Host keyboard mode and explicit key overrides.
    #[serde(rename = "input")]
    pub keyboard: KeyboardConfig,
}

impl AppConfig {
    /// Parses configuration text, using defaults for omitted sections and fields.
    pub fn parse(contents: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(contents)
    }

    /// Finds `spectacular.toml` in the current directory or platform config directory.
    pub fn find_config_file() -> io::Result<Option<PathBuf>> {
        let current_directory = env::current_dir()?;
        Self::select_config_file(&current_directory, Self::user_config_directory().as_deref())
    }

    /// Selects the local config before the optional platform config directory.
    pub fn select_config_file(
        current_directory: &Path,
        user_config_directory: Option<&Path>,
    ) -> io::Result<Option<PathBuf>> {
        let local_config = current_directory.join("spectacular.toml");
        let user_config = user_config_directory.map(|directory| directory.join("spectacular.toml"));

        for path in [Some(local_config), user_config].into_iter().flatten() {
            match fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => return Ok(Some(path)),
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("config path {} is not a file", path.display()),
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("could not inspect config {}: {error}", path.display()),
                    ));
                }
            }
        }

        Ok(None)
    }

    #[cfg(windows)]
    fn user_config_directory() -> Option<PathBuf> {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|path| path.join("Spectacular"))
    }

    #[cfg(not(windows))]
    fn user_config_directory() -> Option<PathBuf> {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .map(|path| path.join("spectacular"))
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|path| path.join(".config").join("spectacular"))
            })
    }

    /// Reads and parses configuration from a file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let contents = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&contents).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// ROM paths from the `[rom]` TOML section.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RomConfig {
    /// Optional 48K ROM path, resolved relative to the config file.
    pub rom48: Option<PathBuf>,
}

/// Host keyboard layout behavior.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MappingMode {
    /// Match host key positions to Spectrum matrix positions.
    Positional,
    /// Match host characters to Spectrum characters and chords.
    #[default]
    Symbolic,
}

/// A host key name accepted in the `[keyboard.overrides]` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostKey {
    /// A printable ASCII character.
    Character(char),
    /// Backspace.
    Backspace,
    /// Delete.
    Delete,
    /// ENTER.
    Enter,
    /// SPACE.
    Space,
    /// ESCAPE.
    Escape,
    /// Left arrow.
    ArrowLeft,
    /// Right arrow.
    ArrowRight,
    /// Up arrow.
    ArrowUp,
    /// Down arrow.
    ArrowDown,
    /// A function key from F1 through F12.
    Function(u8),
}

impl HostKey {
    /// Parses a host-key name used in TOML overrides.
    pub fn from_name(name: &str) -> Option<Self> {
        let uppercase = name.to_ascii_uppercase();
        match uppercase.as_str() {
            "BACKSPACE" => Some(Self::Backspace),
            "DELETE" => Some(Self::Delete),
            "ENTER" | "RETURN" => Some(Self::Enter),
            "SPACE" => Some(Self::Space),
            "ESCAPE" | "ESC" => Some(Self::Escape),
            "ARROWLEFT" | "LEFT" => Some(Self::ArrowLeft),
            "ARROWRIGHT" | "RIGHT" => Some(Self::ArrowRight),
            "ARROWUP" | "UP" => Some(Self::ArrowUp),
            "ARROWDOWN" | "DOWN" => Some(Self::ArrowDown),
            _ => {
                if let Some(number) = uppercase.strip_prefix('F').and_then(|s| s.parse().ok()) {
                    if (1..=12).contains(&number) {
                        return Some(Self::Function(number));
                    }
                }
                let mut characters = name.chars();
                match (characters.next(), characters.next()) {
                    (Some(character), None) if character.is_ascii_graphic() => {
                        Some(Self::Character(character.to_ascii_uppercase()))
                    }
                    _ => None,
                }
            }
        }
    }
}

impl<'de> Deserialize<'de> for HostKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let name = String::deserialize(deserializer)?;
        Self::from_name(&name).ok_or_else(|| D::Error::custom(format!("unknown host key `{name}`")))
    }
}

/// Host mapping settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardConfig {
    /// Mapping strategy; defaults to symbolic mode.
    pub mode: MappingMode,
    /// Explicit host-key mappings, including multi-key Spectrum chords.
    pub overrides: BTreeMap<HostKey, Vec<Key>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawKeyboardConfig {
    #[serde(rename = "keyboard_mode")]
    mode: MappingMode,
    overrides: BTreeMap<HostKey, Vec<RawSpectrumKey>>,
}

struct RawSpectrumKey(Key);

impl<'de> Deserialize<'de> for RawSpectrumKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let name = String::deserialize(deserializer)?;
        parse_spectrum_key(&name)
            .map(Self)
            .ok_or_else(|| D::Error::custom(format!("unknown Spectrum key `{name}`")))
    }
}

impl<'de> Deserialize<'de> for KeyboardConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawKeyboardConfig::deserialize(deserializer)?;
        if raw.overrides.values().any(Vec::is_empty) {
            return Err(D::Error::custom(
                "host-key overrides must map to at least one Spectrum key",
            ));
        }
        let overrides = raw
            .overrides
            .into_iter()
            .map(|(host, keys)| (host, keys.into_iter().map(|key| key.0).collect()))
            .collect();
        Ok(Self {
            mode: raw.mode,
            overrides,
        })
    }
}

fn parse_spectrum_key(name: &str) -> Option<Key> {
    let normalized = name.to_ascii_lowercase().replace(['_', '-', ' '], "");
    match normalized.as_str() {
        "capsshift" => Some(Key::CapsShift),
        "symbolshift" => Some(Key::SymbolShift),
        "enter" | "return" => Some(Key::Enter),
        "space" => Some(Key::Space),
        "0" | "num0" => Some(Key::Num0),
        "1" | "num1" => Some(Key::Num1),
        "2" | "num2" => Some(Key::Num2),
        "3" | "num3" => Some(Key::Num3),
        "4" | "num4" => Some(Key::Num4),
        "5" | "num5" => Some(Key::Num5),
        "6" | "num6" => Some(Key::Num6),
        "7" | "num7" => Some(Key::Num7),
        "8" | "num8" => Some(Key::Num8),
        "9" | "num9" => Some(Key::Num9),
        "a" => Some(Key::A),
        "b" => Some(Key::B),
        "c" => Some(Key::C),
        "d" => Some(Key::D),
        "e" => Some(Key::E),
        "f" => Some(Key::F),
        "g" => Some(Key::G),
        "h" => Some(Key::H),
        "i" => Some(Key::I),
        "j" => Some(Key::J),
        "k" => Some(Key::K),
        "l" => Some(Key::L),
        "m" => Some(Key::M),
        "n" => Some(Key::N),
        "o" => Some(Key::O),
        "p" => Some(Key::P),
        "q" => Some(Key::Q),
        "r" => Some(Key::R),
        "s" => Some(Key::S),
        "t" => Some(Key::T),
        "u" => Some(Key::U),
        "v" => Some(Key::V),
        "w" => Some(Key::W),
        "x" => Some(Key::X),
        "y" => Some(Key::Y),
        "z" => Some(Key::Z),
        _ => None,
    }
}

/// A file read or TOML parse error for the shared application config.
#[derive(Debug)]
pub enum ConfigError {
    /// The config file could not be read.
    Read { path: PathBuf, source: io::Error },
    /// The config file could not be parsed.
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(
                    formatter,
                    "could not read config {}: {source}",
                    path.display()
                )
            }
            Self::Parse { path, source } => {
                write!(
                    formatter,
                    "could not parse config {}: {source}",
                    path.display()
                )
            }
        }
    }
}

impl Error for ConfigError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "spectacular-config-test-{}-{id}",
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
    fn defaults_to_symbolic_mapping_without_overrides() {
        let config = AppConfig::parse("").expect("parse empty config");

        assert_eq!(config.keyboard.mode, MappingMode::Symbolic);
        assert!(config.keyboard.overrides.is_empty());
        assert!(config.rom.rom48.is_none());
    }

    #[test]
    fn existing_sample_config_preserves_rom_and_keyboard_settings() {
        let config = AppConfig::parse(include_str!("../../../spectacular.toml"))
            .expect("parse sample config");

        assert_eq!(config.rom.rom48, Some(PathBuf::from("roms/spec48.rom")));
        assert_eq!(config.keyboard.mode, MappingMode::Symbolic);
    }

    #[test]
    fn parses_keyboard_mode_and_multi_key_overrides() {
        let config = AppConfig::parse(
            "[input]\nkeyboard_mode = \"positional\"\n[input.overrides]\nF1 = [\"Num1\"]\nBackspace = [\"CapsShift\", \"Num0\"]\n",
        )
        .expect("parse keyboard config");

        assert_eq!(config.keyboard.mode, MappingMode::Positional);
        assert_eq!(
            config.keyboard.overrides[&HostKey::Function(1)],
            [Key::Num1]
        );
        assert_eq!(
            config.keyboard.overrides[&HostKey::Backspace],
            [Key::CapsShift, Key::Num0]
        );
    }

    #[test]
    fn invalid_mapping_names_report_the_key_and_source_line() {
        let error =
            AppConfig::parse("[input.overrides]\nMystery = [\"A\"]\n").expect_err("reject key");

        assert!(
            error.to_string().contains("unknown host key `Mystery`"),
            "{error}"
        );
        assert!(error.to_string().contains("line 2"));
    }

    #[test]
    fn invalid_spectrum_mapping_names_are_reported() {
        let error =
            AppConfig::parse("[input.overrides]\nF1 = [\"NotAKey\"]\n").expect_err("reject key");

        assert!(error.to_string().contains("unknown Spectrum key `NotAKey`"));
        assert!(error.to_string().contains("line 2"));
    }

    #[test]
    fn empty_overrides_are_rejected() {
        let error =
            AppConfig::parse("[input.overrides]\nF1 = []\n").expect_err("reject empty override");

        assert!(error
            .to_string()
            .contains("host-key overrides must map to at least one Spectrum key"));
    }

    #[test]
    fn local_config_is_selected_before_platform_config() {
        let current_directory = TestDirectory::new();
        let user_config_directory = TestDirectory::new();
        let local = current_directory.0.join("spectacular.toml");
        let user = user_config_directory.0.join("spectacular.toml");
        fs::write(&local, "").expect("write local config");
        fs::write(&user, "").expect("write user config");

        assert_eq!(
            AppConfig::select_config_file(&current_directory.0, Some(&user_config_directory.0))
                .expect("select config"),
            Some(local.clone())
        );

        fs::remove_file(local).expect("remove local config");
        assert_eq!(
            AppConfig::select_config_file(&current_directory.0, Some(&user_config_directory.0))
                .expect("select user config"),
            Some(user)
        );
    }
}
