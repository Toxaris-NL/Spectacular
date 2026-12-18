//! Host-key to Spectrum-key mapping with reliable chord release.

use crate::config::{HostKey, KeyboardConfig, MappingMode};
use spectacular_core::keyboard::Key;
use std::collections::HashMap;

/// One Spectrum key transition produced by a host key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChange {
    /// Spectrum key whose state changes.
    pub key: Key,
    /// Whether the key is pressed (`true`) or released (`false`).
    pub pressed: bool,
}

/// Stateful host keyboard mapper that keeps Spectrum chords held until key-up.
#[derive(Clone, Debug, Default)]
pub struct HostKeyMapper {
    config: KeyboardConfig,
    pressed_hosts: HashMap<HostKey, Vec<Key>>,
    key_users: HashMap<Key, usize>,
}

impl HostKeyMapper {
    /// Creates a mapper from shared keyboard configuration.
    pub fn new(config: KeyboardConfig) -> Self {
        Self {
            config,
            pressed_hosts: HashMap::new(),
            key_users: HashMap::new(),
        }
    }

    /// Processes a host key-down event.
    ///
    /// `physical_key` is the character at the physical key position, when the GUI
    /// framework provides it. Positional mode uses it instead of the printed key.
    pub fn key_down(&mut self, host_key: HostKey, physical_key: Option<HostKey>) -> Vec<KeyChange> {
        self.key_down_with_identity(host_key, host_key, physical_key)
    }

    /// Processes a host key-down event with a stable identity separate from its mapped key.
    ///
    /// Window systems may report a different logical character on key-up when modifiers are
    /// held. `identity` should therefore come from the physical key code when available.
    pub fn key_down_with_identity(
        &mut self,
        identity: HostKey,
        host_key: HostKey,
        physical_key: Option<HostKey>,
    ) -> Vec<KeyChange> {
        if self.pressed_hosts.contains_key(&identity) {
            return Vec::new();
        }

        let chord = if let Some(override_chord) = self.config.overrides.get(&host_key) {
            override_chord.clone()
        } else {
            map_host_key(host_key, physical_key, self.config.mode)
        };
        let mut changes = Vec::new();
        for key in chord.iter().copied() {
            let users = self.key_users.entry(key).or_default();
            if *users == 0 {
                changes.push(KeyChange { key, pressed: true });
            }
            *users += 1;
        }
        self.pressed_hosts.insert(identity, chord);
        changes
    }

    /// Processes a host key-up event, releasing the chord captured at key-down.
    pub fn key_up(&mut self, host_key: HostKey) -> Vec<KeyChange> {
        let Some(chord) = self.pressed_hosts.remove(&host_key) else {
            return Vec::new();
        };
        let mut changes = Vec::new();
        for key in chord {
            let Some(users) = self.key_users.get_mut(&key) else {
                continue;
            };
            *users -= 1;
            if *users == 0 {
                self.key_users.remove(&key);
                changes.push(KeyChange {
                    key,
                    pressed: false,
                });
            }
        }
        changes
    }

    /// Releases the chord captured under a stable host-key identity.
    pub fn key_up_with_identity(&mut self, identity: HostKey) -> Vec<KeyChange> {
        self.key_up(identity)
    }

    /// Releases every mapped Spectrum key, such as when the GUI loses focus.
    pub fn release_all(&mut self) -> Vec<KeyChange> {
        let changes = self
            .key_users
            .keys()
            .copied()
            .map(|key| KeyChange {
                key,
                pressed: false,
            })
            .collect();
        self.pressed_hosts.clear();
        self.key_users.clear();
        changes
    }
}

fn map_host_key(host_key: HostKey, physical_key: Option<HostKey>, mode: MappingMode) -> Vec<Key> {
    if mode == MappingMode::Positional {
        if let Some(HostKey::Character(character)) = physical_key {
            if let Some(key) = base_key(character) {
                return vec![key];
            }
        }
    }
    symbolic_chord(host_key)
}

fn base_key(character: char) -> Option<Key> {
    Some(match character.to_ascii_uppercase() {
        'A' => Key::A,
        'B' => Key::B,
        'C' => Key::C,
        'D' => Key::D,
        'E' => Key::E,
        'F' => Key::F,
        'G' => Key::G,
        'H' => Key::H,
        'I' => Key::I,
        'J' => Key::J,
        'K' => Key::K,
        'L' => Key::L,
        'M' => Key::M,
        'N' => Key::N,
        'O' => Key::O,
        'P' => Key::P,
        'Q' => Key::Q,
        'R' => Key::R,
        'S' => Key::S,
        'T' => Key::T,
        'U' => Key::U,
        'V' => Key::V,
        'W' => Key::W,
        'X' => Key::X,
        'Y' => Key::Y,
        'Z' => Key::Z,
        '0' => Key::Num0,
        '1' => Key::Num1,
        '2' => Key::Num2,
        '3' => Key::Num3,
        '4' => Key::Num4,
        '5' => Key::Num5,
        '6' => Key::Num6,
        '7' => Key::Num7,
        '8' => Key::Num8,
        '9' => Key::Num9,
        _ => return None,
    })
}

fn symbolic_chord(host_key: HostKey) -> Vec<Key> {
    use HostKey::*;
    match host_key {
        Character(character) => match character.to_ascii_uppercase() {
            character @ ('A'..='Z' | '0'..='9') => base_key(character).into_iter().collect(),
            '"' => vec![Key::SymbolShift, Key::P],
            ',' => vec![Key::SymbolShift, Key::N],
            '.' => vec![Key::SymbolShift, Key::M],
            ';' => vec![Key::SymbolShift, Key::O],
            '\'' => vec![Key::SymbolShift, Key::Num7],
            '!' => vec![Key::SymbolShift, Key::Num1],
            '@' => vec![Key::SymbolShift, Key::Num2],
            '#' => vec![Key::SymbolShift, Key::Num3],
            '$' => vec![Key::SymbolShift, Key::Num4],
            '%' => vec![Key::SymbolShift, Key::Num5],
            '&' => vec![Key::SymbolShift, Key::Num6],
            '(' => vec![Key::SymbolShift, Key::Num8],
            ')' => vec![Key::SymbolShift, Key::Num9],
            '_' => vec![Key::SymbolShift, Key::Num0],
            '<' => vec![Key::SymbolShift, Key::E],
            '>' => vec![Key::SymbolShift, Key::R],
            '?' => vec![Key::SymbolShift, Key::T],
            ':' => vec![Key::SymbolShift, Key::Z],
            '-' => vec![Key::SymbolShift, Key::J],
            '+' => vec![Key::SymbolShift, Key::K],
            '=' => vec![Key::SymbolShift, Key::L],
            '/' => vec![Key::SymbolShift, Key::V],
            '*' => vec![Key::SymbolShift, Key::B],
            '^' => vec![Key::SymbolShift, Key::H],
            '|' => vec![Key::SymbolShift, Key::S],
            '~' => vec![Key::SymbolShift, Key::A],
            '{' => vec![Key::SymbolShift, Key::F],
            '}' => vec![Key::SymbolShift, Key::G],
            _ => Vec::new(),
        },
        Backspace => vec![Key::CapsShift, Key::Num0],
        ArrowLeft => vec![Key::CapsShift, Key::Num5],
        ArrowDown => vec![Key::CapsShift, Key::Num6],
        ArrowUp => vec![Key::CapsShift, Key::Num7],
        ArrowRight => vec![Key::CapsShift, Key::Num8],
        Enter => vec![Key::Enter],
        Space => vec![Key::Space],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(keys: &[Key], pressed: bool) -> Vec<KeyChange> {
        keys.iter()
            .copied()
            .map(|key| KeyChange { key, pressed })
            .collect()
    }

    #[test]
    fn symbolic_punctuation_maps_to_spectrum_chords() {
        let mut mapper = HostKeyMapper::default();
        for (character, key) in [('"', Key::P), (',', Key::N), ('.', Key::M), (';', Key::O)] {
            let host_key = HostKey::Character(character);
            assert_eq!(
                mapper.key_down(host_key, None),
                changes(&[Key::SymbolShift, key], true)
            );
            assert_eq!(
                mapper.key_up(host_key),
                changes(&[Key::SymbolShift, key], false)
            );
        }
    }

    #[test]
    fn positional_mode_uses_physical_key_instead_of_printed_symbol() {
        let config = KeyboardConfig {
            mode: MappingMode::Positional,
            overrides: Default::default(),
        };
        let mut mapper = HostKeyMapper::new(config);

        assert_eq!(
            mapper.key_down(HostKey::Character('A'), Some(HostKey::Character('Q'))),
            changes(&[Key::Q], true)
        );
    }

    #[test]
    fn overrides_and_composite_keys_release_their_full_chord() {
        let config = KeyboardConfig {
            mode: MappingMode::Symbolic,
            overrides: [(HostKey::Function(1), vec![Key::CapsShift, Key::Num1])]
                .into_iter()
                .collect(),
        };
        let mut mapper = HostKeyMapper::new(config);

        assert_eq!(
            mapper.key_down(HostKey::Function(1), None),
            changes(&[Key::CapsShift, Key::Num1], true)
        );
        assert_eq!(
            mapper.key_up(HostKey::Function(1)),
            changes(&[Key::CapsShift, Key::Num1], false)
        );
        assert_eq!(
            mapper.key_down(HostKey::Backspace, None),
            changes(&[Key::CapsShift, Key::Num0], true)
        );
        assert_eq!(
            mapper.key_up(HostKey::Backspace),
            changes(&[Key::CapsShift, Key::Num0], false)
        );
    }

    #[test]
    fn cursor_keys_map_to_caps_shift_number_chords() {
        let mut mapper = HostKeyMapper::default();
        for (host_key, number_key) in [
            (HostKey::ArrowLeft, Key::Num5),
            (HostKey::ArrowDown, Key::Num6),
            (HostKey::ArrowUp, Key::Num7),
            (HostKey::ArrowRight, Key::Num8),
        ] {
            assert_eq!(
                mapper.key_down(host_key, None),
                changes(&[Key::CapsShift, number_key], true)
            );
            assert_eq!(
                mapper.key_up(host_key),
                changes(&[Key::CapsShift, number_key], false)
            );
        }
    }

    #[test]
    fn shared_shift_key_is_not_released_while_another_chord_uses_it() {
        let mut mapper = HostKeyMapper::default();

        mapper.key_down(HostKey::Backspace, None);
        mapper.key_down(HostKey::ArrowLeft, None);
        assert_eq!(
            mapper.key_up(HostKey::Backspace),
            changes(&[Key::Num0], false)
        );
        assert_eq!(
            mapper.key_up(HostKey::ArrowLeft),
            changes(&[Key::CapsShift, Key::Num5], false)
        );
    }

    #[test]
    fn focus_loss_releases_all_currently_pressed_keys() {
        let mut mapper = HostKeyMapper::default();
        mapper.key_down(HostKey::Backspace, None);
        mapper.key_down(HostKey::Character('"'), None);

        let mut released = mapper.release_all();
        released.sort_by_key(|change| change.key as u8);
        let mut expected = changes(
            &[Key::CapsShift, Key::Num0, Key::SymbolShift, Key::P],
            false,
        );
        expected.sort_by_key(|change| change.key as u8);
        assert_eq!(released, expected);
        assert!(mapper.key_up(HostKey::Backspace).is_empty());
    }

    #[test]
    fn physical_identity_releases_the_original_logical_chord() {
        let mut mapper = HostKeyMapper::default();
        let physical_identity = HostKey::Character('Q');

        assert_eq!(
            mapper.key_down_with_identity(
                physical_identity,
                HostKey::Character('"'),
                Some(HostKey::Character('P')),
            ),
            changes(&[Key::SymbolShift, Key::P], true)
        );
        assert_eq!(
            mapper.key_up_with_identity(physical_identity),
            changes(&[Key::SymbolShift, Key::P], false)
        );
    }
}
