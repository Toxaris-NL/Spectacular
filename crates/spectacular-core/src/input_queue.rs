//! Deterministic text-to-key input scheduled in emulated frames.

use crate::keyboard::{Key, Keyboard};
use std::{collections::VecDeque, error::Error, fmt};

/// Default number of frames for which each typed key chord is held.
pub const DEFAULT_HOLD_FRAMES: u32 = 3;
/// Default number of frames between typed key chords.
pub const DEFAULT_GAP_FRAMES: u32 = 2;

/// An error converting or scheduling scripted keyboard input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    /// The text contains a character that has no Spectrum key sequence.
    UnsupportedCharacter(char),
    /// A hold duration of zero frames is invalid.
    ZeroHoldFrames,
    /// The requested input would overflow the frame counter.
    FrameOverflow,
}

impl fmt::Display for InputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedCharacter(character) => {
                write!(formatter, "no Spectrum key sequence for {character:?}")
            }
            Self::ZeroHoldFrames => {
                formatter.write_str("key hold duration must be at least one frame")
            }
            Self::FrameOverflow => formatter.write_str("scripted input exceeds the frame counter"),
        }
    }
}

impl Error for InputError {}

#[derive(Clone, Debug, PartialEq, Eq)]
struct KeyEvent {
    frame: u64,
    keys: Vec<Key>,
}

/// A frame-driven queue of Spectrum key chords.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputQueue {
    events: VecDeque<KeyEvent>,
    held_keys: Vec<Key>,
    next_frame: u64,
    hold_frames: u32,
    gap_frames: u32,
}

impl Default for InputQueue {
    fn default() -> Self {
        Self {
            events: VecDeque::new(),
            held_keys: Vec::new(),
            next_frame: 0,
            hold_frames: DEFAULT_HOLD_FRAMES,
            gap_frames: DEFAULT_GAP_FRAMES,
        }
    }
}

impl InputQueue {
    /// Changes the durations used for subsequently queued key chords.
    pub fn set_timing(&mut self, hold_frames: u32, gap_frames: u32) -> Result<(), InputError> {
        if hold_frames == 0 {
            return Err(InputError::ZeroHoldFrames);
        }
        self.hold_frames = hold_frames;
        self.gap_frames = gap_frames;
        Ok(())
    }

    /// Converts text to key chords and appends them at the next available frame.
    ///
    /// Newlines become ENTER; `PRINT` and `RUN` are entered using their BASIC
    /// keyword keys when outside quoted text.
    pub fn enqueue_text(&mut self, text: &str, current_frame: u64) -> Result<(), InputError> {
        let chords = text_to_key_chords(text)?;
        let mut frame = self.next_frame.max(current_frame);
        let mut scheduled = Vec::new();

        for chord in chords {
            scheduled.push(KeyEvent { frame, keys: chord });
            frame = frame
                .checked_add(u64::from(self.hold_frames))
                .ok_or(InputError::FrameOverflow)?;
            scheduled.push(KeyEvent {
                frame,
                keys: Vec::new(),
            });
            frame = frame
                .checked_add(u64::from(self.gap_frames))
                .ok_or(InputError::FrameOverflow)?;
        }

        self.events.extend(scheduled);
        self.next_frame = frame;
        Ok(())
    }

    pub(crate) fn apply_frame(&mut self, frame: u64, keyboard: &mut Keyboard) -> bool {
        let mut key_pressed = false;
        loop {
            if !self
                .events
                .front()
                .is_some_and(|event| event.frame <= frame)
            {
                break;
            }
            let Some(event) = self.events.pop_front() else {
                break;
            };
            key_pressed |= !event.keys.is_empty();
            for key in self.held_keys.drain(..) {
                keyboard.set_key(key, false);
            }
            for &key in &event.keys {
                keyboard.set_key(key, true);
            }
            self.held_keys = event.keys;
        }
        key_pressed
    }
}

/// Checks that every character can be entered through the Spectrum keyboard.
pub fn validate_text(text: &str) -> Result<(), InputError> {
    text_to_key_chords(text).map(|_| ())
}

fn text_to_key_chords(text: &str) -> Result<Vec<Vec<Key>>, InputError> {
    let mut chords = Vec::new();
    let mut index = 0;
    let mut inside_quotes = false;

    while index < text.len() {
        if !inside_quotes {
            if let Some((key, length)) = basic_keyword_at(text, index) {
                chords.push(vec![key]);
                index += length;
                continue;
            }
        }

        let Some(character) = text[index..].chars().next() else {
            break;
        };
        let character_length = character.len_utf8();
        let chord = match character {
            '"' => {
                inside_quotes = !inside_quotes;
                vec![Key::SymbolShift, Key::P]
            }
            '\n' => {
                inside_quotes = false;
                vec![Key::Enter]
            }
            '\r' => {
                if text[index + character_length..].starts_with('\n') {
                    index += character_length;
                    continue;
                }
                return Err(InputError::UnsupportedCharacter(character));
            }
            ' ' => vec![Key::Space],
            '0' => vec![Key::Num0],
            '1' => vec![Key::Num1],
            '2' => vec![Key::Num2],
            '3' => vec![Key::Num3],
            '4' => vec![Key::Num4],
            '5' => vec![Key::Num5],
            '6' => vec![Key::Num6],
            '7' => vec![Key::Num7],
            '8' => vec![Key::Num8],
            '9' => vec![Key::Num9],
            'a'..='z' => {
                vec![letter_key(character).ok_or(InputError::UnsupportedCharacter(character))?]
            }
            'A'..='Z' => vec![
                Key::CapsShift,
                letter_key(character).ok_or(InputError::UnsupportedCharacter(character))?,
            ],
            '!' => vec![Key::SymbolShift, Key::Num1],
            '@' => vec![Key::SymbolShift, Key::Num2],
            '#' => vec![Key::SymbolShift, Key::Num3],
            '$' => vec![Key::SymbolShift, Key::Num4],
            '%' => vec![Key::SymbolShift, Key::Num5],
            '&' => vec![Key::SymbolShift, Key::Num6],
            '\'' => vec![Key::SymbolShift, Key::Num7],
            '(' => vec![Key::SymbolShift, Key::Num8],
            ')' => vec![Key::SymbolShift, Key::Num9],
            '_' => vec![Key::SymbolShift, Key::Num0],
            '<' => vec![Key::SymbolShift, Key::E],
            '>' => vec![Key::SymbolShift, Key::R],
            '?' => vec![Key::SymbolShift, Key::T],
            ';' => vec![Key::SymbolShift, Key::O],
            ',' => vec![Key::SymbolShift, Key::N],
            '.' => vec![Key::SymbolShift, Key::M],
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
            _ => return Err(InputError::UnsupportedCharacter(character)),
        };
        chords.push(chord);
        index += character_length;
    }

    Ok(chords)
}

fn basic_keyword_at(text: &str, index: usize) -> Option<(Key, usize)> {
    const KEYWORDS: [(&str, Key); 2] = [("PRINT", Key::P), ("RUN", Key::R)];

    for (keyword, key) in KEYWORDS {
        let end = index.checked_add(keyword.len())?;
        if !text
            .get(index..end)
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(keyword))
        {
            continue;
        }
        let previous_is_word = text[..index]
            .chars()
            .next_back()
            .is_some_and(|character| character.is_ascii_alphanumeric());
        let next_is_word = text[end..]
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphanumeric());
        if !previous_is_word && !next_is_word {
            return Some((key, keyword.len()));
        }
    }
    None
}

fn letter_key(character: char) -> Option<Key> {
    match character.to_ascii_uppercase() {
        'A' => Some(Key::A),
        'B' => Some(Key::B),
        'C' => Some(Key::C),
        'D' => Some(Key::D),
        'E' => Some(Key::E),
        'F' => Some(Key::F),
        'G' => Some(Key::G),
        'H' => Some(Key::H),
        'I' => Some(Key::I),
        'J' => Some(Key::J),
        'K' => Some(Key::K),
        'L' => Some(Key::L),
        'M' => Some(Key::M),
        'N' => Some(Key::N),
        'O' => Some(Key::O),
        'P' => Some(Key::P),
        'Q' => Some(Key::Q),
        'R' => Some(Key::R),
        'S' => Some(Key::S),
        'T' => Some(Key::T),
        'U' => Some(Key::U),
        'V' => Some(Key::V),
        'W' => Some(Key::W),
        'X' => Some(Key::X),
        'Y' => Some(Key::Y),
        'Z' => Some(Key::Z),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_the_m3_program_to_spectrum_key_chords() {
        assert_eq!(
            text_to_key_chords("10 PRINT \"HI\"\nRUN\n").unwrap(),
            [
                vec![Key::Num1],
                vec![Key::Num0],
                vec![Key::Space],
                vec![Key::P],
                vec![Key::Space],
                vec![Key::SymbolShift, Key::P],
                vec![Key::CapsShift, Key::H],
                vec![Key::CapsShift, Key::I],
                vec![Key::SymbolShift, Key::P],
                vec![Key::Enter],
                vec![Key::R],
                vec![Key::Enter],
            ]
        );
    }

    #[test]
    fn maps_lowercase_and_shifted_symbols_to_key_chords() {
        assert_eq!(
            text_to_key_chords("hi!,").unwrap(),
            [
                vec![Key::H],
                vec![Key::I],
                vec![Key::SymbolShift, Key::Num1],
                vec![Key::SymbolShift, Key::N],
            ]
        );
        assert_eq!(
            text_to_key_chords("HI").unwrap(),
            [vec![Key::CapsShift, Key::H], vec![Key::CapsShift, Key::I],]
        );
    }

    #[test]
    fn applies_default_hold_and_gap_frames() {
        let mut queue = InputQueue::default();
        let mut keyboard = Keyboard::default();
        queue.enqueue_text("AB", 0).unwrap();

        for frame in 0..3 {
            queue.apply_frame(frame, &mut keyboard);
            assert_eq!(keyboard.read_port(0xFDFE), 0xFE);
        }
        queue.apply_frame(3, &mut keyboard);
        assert_eq!(keyboard.read_port(0xFDFE), 0xFF);
        queue.apply_frame(4, &mut keyboard);
        assert_eq!(keyboard.read_port(0xFDFE), 0xFF);
        queue.apply_frame(5, &mut keyboard);
        assert_eq!(keyboard.read_port(0x7FFE), 0xEF);
    }

    #[test]
    fn timing_can_be_changed_for_future_key_chords() {
        let mut queue = InputQueue::default();
        let mut keyboard = Keyboard::default();
        queue.set_timing(1, 0).unwrap();
        queue.enqueue_text("A", 0).unwrap();

        queue.apply_frame(0, &mut keyboard);
        assert_eq!(keyboard.read_port(0xFDFE), 0xFE);
        queue.apply_frame(1, &mut keyboard);
        assert_eq!(keyboard.read_port(0xFDFE), 0xFF);
    }

    #[test]
    fn unsupported_characters_return_an_error_without_scheduling_partial_input() {
        let mut queue = InputQueue::default();

        assert_eq!(
            queue.enqueue_text("A€", 0),
            Err(InputError::UnsupportedCharacter('€'))
        );
        assert!(queue.events.is_empty());
    }
}
