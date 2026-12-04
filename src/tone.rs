/// refid: 165
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Adjust {
    pub brightness: i32,
    pub contrast: i32,
    pub invert: bool,
}

impl Adjust {
    pub fn is_unchanged(self) -> bool {
        self == Adjust::default()
    }

    /// refid: 166
    pub fn map(self, value: f64) -> f64 {
        let brightness = f64::from(self.brightness) / 200.0;
        let mut value = if brightness < 0.0 {
            value * (1.0 + brightness)
        } else {
            value + (1.0 - value) * brightness
        };
        let slant = ((f64::from(self.contrast) / 100.0 + 1.0) * std::f64::consts::FRAC_PI_4).tan();
        value = ((value - 0.5) * slant + 0.5).clamp(0.0, 1.0);
        if self.invert { 1.0 - value } else { value }
    }

    pub fn lut(self) -> [u8; 256] {
        let mut table = [0u8; 256];
        for (index, entry) in table.iter_mut().enumerate() {
            *entry = (self.map(index as f64 / 255.0) * 255.0).round() as u8;
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_identity() {
        let table = Adjust::default().lut();
        for (index, entry) in table.iter().enumerate() {
            assert_eq!(*entry as usize, index);
        }
    }

    #[test]
    fn invert_reverses() {
        let table = Adjust { invert: true, ..Adjust::default() }.lut();
        for (index, entry) in table.iter().enumerate() {
            assert_eq!(*entry as usize, 255 - index);
        }
    }

    #[test]
    fn slider_ends() {
        let flat = Adjust { contrast: -100, ..Adjust::default() }.lut();
        assert!(flat.iter().all(|entry| *entry == 128));
        let hard = Adjust { contrast: 100, ..Adjust::default() }.lut();
        assert_eq!((hard[0], hard[100], hard[200], hard[255]), (0, 0, 255, 255));
        let dark = Adjust { brightness: -100, ..Adjust::default() }.lut();
        assert_eq!((dark[0], dark[255]), (0, 128));
        let light = Adjust { brightness: 100, ..Adjust::default() }.lut();
        assert_eq!((light[0], light[255]), (128, 255));
    }

    #[test]
    fn curves_rise() {
        for brightness in [-100, -50, 0, 50, 100] {
            for contrast in [-100, -50, 0, 50, 100] {
                let table = Adjust { brightness, contrast, invert: false }.lut();
                assert!(table.windows(2).all(|pair| pair[0] <= pair[1]));
            }
        }
    }
}
