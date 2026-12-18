//! Host-independent 40-key keyboard matrix for the 48K Spectrum.

/// One of the 40 keys in the Spectrum's 8x5 keyboard matrix.
///
/// The discriminants follow the row-major order in the 48K keyboard matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Key {
    /// CAPS SHIFT.
    CapsShift = 0,
    /// Z.
    Z,
    /// X.
    X,
    /// C.
    C,
    /// V.
    V,
    /// A.
    A,
    /// S.
    S,
    /// D.
    D,
    /// F.
    F,
    /// G.
    G,
    /// Q.
    Q,
    /// W.
    W,
    /// E.
    E,
    /// R.
    R,
    /// T.
    T,
    /// 1.
    Num1,
    /// 2.
    Num2,
    /// 3.
    Num3,
    /// 4.
    Num4,
    /// 5.
    Num5,
    /// 0.
    Num0,
    /// 9.
    Num9,
    /// 8.
    Num8,
    /// 7.
    Num7,
    /// 6.
    Num6,
    /// P.
    P,
    /// O.
    O,
    /// I.
    I,
    /// U.
    U,
    /// Y.
    Y,
    /// ENTER.
    Enter,
    /// L.
    L,
    /// K.
    K,
    /// J.
    J,
    /// H.
    H,
    /// SPACE.
    Space,
    /// SYMBOL SHIFT.
    SymbolShift,
    /// M.
    M,
    /// N.
    N,
    /// B.
    B,
}

impl Key {
    const fn matrix_position(self) -> (usize, u8) {
        let position = self as usize;
        (position / 5, 1_u8 << (position % 5))
    }
}

/// Pressed state for the 48K Spectrum's active-low keyboard matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyboard {
    rows: [u8; 8],
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { rows: [0x1F; 8] }
    }
}

impl Keyboard {
    /// Sets or releases one key in the matrix.
    pub fn set_key(&mut self, key: Key, pressed: bool) {
        let (row, column) = key.matrix_position();
        if pressed {
            self.rows[row] &= !column;
        } else {
            self.rows[row] |= column;
        }
    }

    /// Reads the keyboard lines for a port whose low byte decodes to the ULA.
    ///
    /// A zero bit in address lines A8-A15 selects a half-row. Selected rows are
    /// ANDed, as on the hardware. Non-ULA ports return `0xFF`.
    pub fn read_port(&self, port: u16) -> u8 {
        if port & 1 != 0 {
            return 0xFF;
        }

        let row_select = (port >> 8) as u8;
        let mut keys = 0x1F;
        for (row, row_keys) in self.rows.iter().enumerate() {
            if row_select & (1_u8 << row) == 0 {
                keys &= row_keys;
            }
        }
        0xE0 | keys
    }

    pub(crate) fn any_pressed(&self) -> bool {
        self.rows.iter().any(|row| row & 0x1F != 0x1F)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [Key; 40] = [
        Key::CapsShift,
        Key::Z,
        Key::X,
        Key::C,
        Key::V,
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::G,
        Key::Q,
        Key::W,
        Key::E,
        Key::R,
        Key::T,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num0,
        Key::Num9,
        Key::Num8,
        Key::Num7,
        Key::Num6,
        Key::P,
        Key::O,
        Key::I,
        Key::U,
        Key::Y,
        Key::Enter,
        Key::L,
        Key::K,
        Key::J,
        Key::H,
        Key::Space,
        Key::SymbolShift,
        Key::M,
        Key::N,
        Key::B,
    ];

    fn port_for_row(row: u8) -> u16 {
        (u16::from(!(1_u8 << row)) << 8) | 0x00FE
    }

    #[test]
    fn every_key_maps_to_one_matrix_position() {
        let mut positions = [false; 40];
        for key in KEYS {
            let position = key as usize;
            assert!(!positions[position]);
            positions[position] = true;

            let mut keyboard = Keyboard::default();
            keyboard.set_key(key, true);
            assert_eq!(
                keyboard.read_port(port_for_row((position / 5) as u8)) & 0x1F,
                0x1F & !(1 << (position % 5))
            );
        }
        assert!(positions.into_iter().all(|position| position));
    }

    #[test]
    fn unpressed_and_non_ula_reads_are_high() {
        let keyboard = Keyboard::default();

        assert_eq!(keyboard.read_port(port_for_row(1)), 0xFF);
        assert_eq!(keyboard.read_port(0xFDFD), 0xFF);
    }

    #[test]
    fn selected_rows_are_anded() {
        let mut keyboard = Keyboard::default();
        keyboard.set_key(Key::A, true);
        keyboard.set_key(Key::Q, true);

        assert_eq!(keyboard.read_port(0xFCFE), 0xFE);
    }
}
