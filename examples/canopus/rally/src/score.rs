//! A score and its single undo point fit into one 32-bit atomic.
//! The module does not need an allocator or a mutable global reference.
pub const LEFT: u32 = 1;
pub const RIGHT: u32 = 2;
pub const UNDO: u32 = 3;
pub const RESET: u32 = 4;
pub const START: u32 = 0xffff_0000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Score(pub u8, pub u8);

impl Score {
    pub fn read(word: u32) -> Self {
        Self(word as u8, (word >> 8) as u8)
    }

    pub fn winner(self) -> Option<u32> {
        let Self(a, b) = self;
        if a.max(b) == 21 || (a.max(b) >= 11 && a.abs_diff(b) >= 2) {
            Some(if a > b { LEFT } else { RIGHT })
        } else {
            None
        }
    }

    pub fn text(self) -> [u8; 8] {
        let Self(a, b) = self;
        [
            b'0' + a / 10,
            b'0' + a % 10,
            b' ',
            b':',
            b' ',
            b'0' + b / 10,
            b'0' + b % 10,
            0,
        ]
    }
}

pub fn advance(word: u32, event: u32) -> Option<u32> {
    let before = word & 0xffff;
    match event {
        UNDO if word >> 16 != 0xffff => Some(START | (word >> 16)),
        RESET => Some(START),
        LEFT | RIGHT if Score::read(word).winner().is_none() => {
            #[cfg(feature = "native-score")]
            let point = {
                unsafe extern "C" {
                    fn rally_point(side: u32) -> u32;
                }
                // This branch has already checked the side is LEFT or RIGHT.
                unsafe { rally_point(event) }
            };
            #[cfg(not(feature = "native-score"))]
            let point = if event == LEFT { 1 } else { 256 };
            Some((before << 16) | (before + point))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deuce_last_point_and_cap() {
        let mut w = START;
        assert_eq!(advance(w, UNDO), None);
        for _ in 0..10 {
            w = advance(advance(w, LEFT).unwrap(), RIGHT).unwrap();
        }
        let a = advance(w, LEFT).unwrap();
        assert_eq!(Score::read(a).winner(), None);
        let win = advance(a, LEFT).unwrap();
        assert_eq!(Score::read(win).winner(), Some(LEFT));
        assert!(advance(win, RIGHT).is_none());
        assert_eq!(Score::read(advance(win, UNDO).unwrap()), Score(11, 10));
        for _ in 0..10 {
            w = advance(advance(w, LEFT).unwrap(), RIGHT).unwrap();
        }
        let win = advance(w, RIGHT).unwrap();
        assert_eq!(&Score::read(win).text(), b"20 : 21\0");
        assert_eq!(Score::read(win).winner(), Some(RIGHT));
        assert_eq!(advance(win, RESET), Some(START));
    }

    #[test]
    fn undo_restores_only_the_last_point() {
        let w = advance(advance(START, RIGHT).unwrap(), LEFT).unwrap();
        let undone = advance(w, UNDO).unwrap();
        assert_eq!(&Score::read(undone).text(), b"00 : 01\0");
        assert!(advance(undone, UNDO).is_none());
        assert!(advance(w, 99).is_none());
    }
}
