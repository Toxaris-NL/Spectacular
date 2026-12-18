#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fields {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub p: u8,
    pub q: u8,
}

pub(crate) fn decode(opcode: u8) -> Fields {
    let x = opcode >> 6;
    let y = (opcode >> 3) & 7;
    let z = opcode & 7;
    Fields {
        x,
        y,
        z,
        p: y >> 1,
        q: y & 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_z80_opcode_bit_fields() {
        assert_eq!(
            decode(0b10_101_011),
            Fields {
                x: 2,
                y: 5,
                z: 3,
                p: 2,
                q: 1,
            }
        );
    }
}
