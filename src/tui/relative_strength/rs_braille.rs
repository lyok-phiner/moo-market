#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrailleCell(u8);

impl BrailleCell {
    pub fn set(&mut self, right: bool, row: usize) {
        let bit = match (right, row) {
            (false, 0) => 0,
            (false, 1) => 1,
            (false, 2) => 2,
            (false, 3) => 6,
            (true, 0) => 3,
            (true, 1) => 4,
            (true, 2) => 5,
            (true, 3) => 7,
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
    fn columns_map_to_unicode_braille_bits() {
        let mut left_top = BrailleCell::default();
        left_top.set(false, 0);
        let mut left_bottom = BrailleCell::default();
        left_bottom.set(false, 3);
        let mut right_top = BrailleCell::default();
        right_top.set(true, 0);
        let mut right_bottom = BrailleCell::default();
        right_bottom.set(true, 3);
        assert_eq!(left_top.to_char(), '⠁');
        assert_eq!(left_bottom.to_char(), '⡀');
        assert_eq!(right_top.to_char(), '⠈');
        assert_eq!(right_bottom.to_char(), '⢀');
        let mut both = BrailleCell::default();
        both.set(false, 0);
        both.set(true, 0);
        assert_eq!(both.to_char(), '⠉');
        assert_eq!(BrailleCell::default().to_char(), '⠀');
    }
}
