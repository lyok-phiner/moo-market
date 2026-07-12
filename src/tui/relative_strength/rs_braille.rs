#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrailleCell(u8);

impl BrailleCell {
    pub fn set_minute_dot(&mut self, row: usize) {
        let bit = match row {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 6,
            _ => return,
        };
        self.0 |= 1 << bit;
    }

    pub fn to_char(self) -> char {
        char::from_u32(0x2800 + u32::from(self.0)).unwrap_or(' ')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_column_uses_left_braille_dots() {
        let mut top = BrailleCell::default();
        top.set_minute_dot(0);
        let mut bottom = BrailleCell::default();
        bottom.set_minute_dot(3);
        assert_eq!(top.to_char(), '⠁');
        assert_eq!(bottom.to_char(), '⡀');
        assert_eq!(BrailleCell::default().to_char(), '⠀');
    }
}
