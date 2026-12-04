/// refid: 79
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Orient {
    pub transpose: bool,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Orient {
    pub const NORMAL: Orient = Orient { transpose: false, flip_x: false, flip_y: false };

    pub fn from_exif(value: u16) -> Orient {
        let (transpose, flip_x, flip_y) = match value {
            2 => (false, true, false),
            3 => (false, true, true),
            4 => (false, false, true),
            5 => (true, false, false),
            6 => (true, true, false),
            7 => (true, true, true),
            8 => (true, false, true),
            _ => (false, false, false),
        };
        Orient { transpose, flip_x, flip_y }
    }

    pub fn to_exif(self) -> u16 {
        match (self.transpose, self.flip_x, self.flip_y) {
            (false, false, false) => 1,
            (false, true, false) => 2,
            (false, true, true) => 3,
            (false, false, true) => 4,
            (true, false, false) => 5,
            (true, true, false) => 6,
            (true, true, true) => 7,
            (true, false, true) => 8,
        }
    }

    pub fn rotated_cw(self) -> Orient {
        Orient { transpose: !self.transpose, flip_x: !self.flip_y, flip_y: self.flip_x }
    }

    pub fn rotated_ccw(self) -> Orient {
        Orient { transpose: !self.transpose, flip_x: self.flip_y, flip_y: !self.flip_x }
    }

    pub fn is_normal(self) -> bool {
        self == Orient::NORMAL
    }

    /// refid: 80
    pub fn shown_size(self, width: u32, height: u32) -> (u32, u32) {
        if self.transpose { (height, width) } else { (width, height) }
    }

    /// refid: 81
    pub fn to_stored(self, x: u32, y: u32, width: u32, height: u32) -> (u32, u32) {
        let (shown_w, shown_h) = self.shown_size(width, height);
        let x = if self.flip_x { shown_w - 1 - x } else { x };
        let y = if self.flip_y { shown_h - 1 - y } else { y };
        if self.transpose { (y, x) } else { (x, y) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_round_trip() {
        for value in 1..=8 {
            assert_eq!(Orient::from_exif(value).to_exif(), value);
        }
    }

    #[test]
    fn four_turns_are_identity() {
        for value in 1..=8 {
            let start = Orient::from_exif(value);
            let cw = start.rotated_cw().rotated_cw().rotated_cw().rotated_cw();
            let ccw = start.rotated_ccw().rotated_ccw().rotated_ccw().rotated_ccw();
            assert_eq!(cw, start);
            assert_eq!(ccw, start);
            assert_eq!(start.rotated_cw().rotated_ccw(), start);
        }
    }

    #[test]
    fn clockwise_turn_matches_exif() {
        assert_eq!(Orient::NORMAL.rotated_cw().to_exif(), 6);
        assert_eq!(Orient::NORMAL.rotated_cw().rotated_cw().to_exif(), 3);
        assert_eq!(Orient::NORMAL.rotated_ccw().to_exif(), 8);
    }

    #[test]
    fn clockwise_turn_moves_top_left_to_top_right() {
        let orient = Orient::from_exif(6);
        let (width, height) = (4, 3);
        let (shown_w, shown_h) = orient.shown_size(width, height);
        assert_eq!((shown_w, shown_h), (3, 4));
        assert_eq!(orient.to_stored(shown_w - 1, 0, width, height), (0, 0));
        assert_eq!(orient.to_stored(0, 0, width, height), (0, height - 1));
    }

    #[test]
    fn rotation_matches_pixel_mapping() {
        let (width, height) = (5, 3);
        for value in 1..=8 {
            let before = Orient::from_exif(value);
            let after = before.rotated_cw();
            let (bw, bh) = before.shown_size(width, height);
            let (aw, ah) = after.shown_size(width, height);
            assert_eq!((aw, ah), (bh, bw));
            for y in 0..ah {
                for x in 0..aw {
                    let via_before = before.to_stored(y, bh - 1 - x, width, height);
                    assert_eq!(after.to_stored(x, y, width, height), via_before);
                }
            }
        }
    }
}
