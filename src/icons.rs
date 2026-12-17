pub const ICON_SIZE: usize = 16;

pub type IconPixels = [u32; ICON_SIZE * ICON_SIZE];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconId {
    Options,
    Actions,
    SortBy,
    WindowTitle,
    Brightness,
    Contrast,
    Effects,
    Interval,
    Transparency,
    AlwaysOnTopOff,
    AlwaysOnTopOn,
    SlideshowOff,
    SlideshowOn,
    ShuffleOff,
    ShuffleOn,
    RepeatOff,
    RepeatOn,
    FullscreenOff,
    FullscreenOn,
    FitToWindow,
    RotateLeft,
    RotateRight,
    Save,
    Invert,
    BackgroundBlack,
    BackgroundGray,
    BackgroundWhite,
    BackgroundCheckerboard,
    ArrowUp,
    ArrowDown,
    DropDown,
    Playback,
    Position,
    Volume,
    Play,
    Pause,
    MuteOff,
    MuteOn,
}

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// refid: 57
pub fn icon(id: IconId) -> &'static IconPixels {
    &ICONS[id as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    const TOGGLES: [(IconId, IconId); 7] = [
        (IconId::MuteOff, IconId::MuteOn),
        (IconId::Play, IconId::Pause),
        (IconId::AlwaysOnTopOff, IconId::AlwaysOnTopOn),
        (IconId::SlideshowOff, IconId::SlideshowOn),
        (IconId::ShuffleOff, IconId::ShuffleOn),
        (IconId::RepeatOff, IconId::RepeatOn),
        (IconId::FullscreenOff, IconId::FullscreenOn),
    ];

    const PANEL: u32 = 0x1E2127;
    const BUTTON_FACE: u32 = 0x2B303A;
    const BUTTON_SIZE: usize = 20;
    const LARGE: usize = 8;
    const GAP: usize = 8;
    const PER_ROW: usize = 5;
    const OVERVIEW_SCALE: usize = 3;

    const ALL: [IconId; 38] = [
        IconId::Options,
        IconId::Actions,
        IconId::SortBy,
        IconId::WindowTitle,
        IconId::Brightness,
        IconId::Contrast,
        IconId::Effects,
        IconId::Interval,
        IconId::Transparency,
        IconId::AlwaysOnTopOff,
        IconId::AlwaysOnTopOn,
        IconId::SlideshowOff,
        IconId::SlideshowOn,
        IconId::ShuffleOff,
        IconId::ShuffleOn,
        IconId::RepeatOff,
        IconId::RepeatOn,
        IconId::FullscreenOff,
        IconId::FullscreenOn,
        IconId::FitToWindow,
        IconId::RotateLeft,
        IconId::RotateRight,
        IconId::Save,
        IconId::Invert,
        IconId::BackgroundBlack,
        IconId::BackgroundGray,
        IconId::BackgroundWhite,
        IconId::BackgroundCheckerboard,
        IconId::ArrowUp,
        IconId::ArrowDown,
        IconId::DropDown,
        IconId::Playback,
        IconId::Position,
        IconId::Volume,
        IconId::Play,
        IconId::Pause,
        IconId::MuteOff,
        IconId::MuteOn,
    ];

    /// refid: 58
    fn file_name(id: IconId) -> String {
        let mut name = String::new();
        for letter in format!("{id:?}").chars() {
            if letter.is_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.extend(letter.to_lowercase());
        }
        name
    }

    #[test]
    fn the_files_are_in_enum_order() {
        assert_eq!(ALL.len(), IconId::MuteOn as usize + 1);
        assert_eq!(NAMES.len(), ALL.len());
        for (position, id) in ALL.iter().enumerate() {
            assert_eq!(*id as usize, position, "{id:?}");
            assert_eq!(NAMES[position], file_name(*id));
        }
    }

    #[test]
    fn the_table_holds_the_pixels_of_the_files() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
        for id in ALL {
            let file = image::open(folder.join(file_name(id) + ".png")).unwrap().into_rgba8();
            let pixels: Vec<u32> = file.pixels().map(|pixel| u32::from_be_bytes([pixel[3], pixel[0], pixel[1], pixel[2]])).collect();
            assert!(icon(id).as_slice() == pixels.as_slice(), "{id:?}");
        }
    }

    #[test]
    fn no_icon_is_empty() {
        for id in ALL {
            let opaque = icon(id).iter().filter(|pixel| *pixel >> 24 != 0).count();
            assert!(opaque > 0, "{id:?} has no visible pixel");
        }
    }

    #[test]
    fn every_on_icon_differs_from_its_off_icon() {
        for (off, on) in TOGGLES {
            assert!(icon(off) != icon(on), "{on:?} equals {off:?}");
        }
    }

    #[test]
    fn no_two_icons_are_equal() {
        for (position, first) in ALL.iter().enumerate() {
            for second in &ALL[position + 1..] {
                assert!(icon(*first) != icon(*second), "{first:?} equals {second:?}");
            }
        }
    }

    fn rgb(colour: u32) -> Rgb<u8> {
        Rgb([(colour >> 16) as u8, (colour >> 8) as u8, colour as u8])
    }

    fn fill(sheet: &mut RgbImage, left: usize, top: usize, width: usize, height: usize, colour: u32) {
        for y in top..top + height {
            for x in left..left + width {
                sheet.put_pixel(x as u32, y as u32, rgb(colour));
            }
        }
    }

    fn draw(sheet: &mut RgbImage, id: IconId, left: usize, top: usize, scale: usize) {
        for (index, pixel) in icon(id).iter().enumerate() {
            let alpha = pixel >> 24;
            if alpha == 0 {
                continue;
            }
            assert_eq!(alpha, 0xFF, "{id:?} has a half transparent pixel, which this preview does not blend");
            let x = left + index % ICON_SIZE * scale;
            let y = top + index / ICON_SIZE * scale;
            fill(sheet, x, y, scale, scale, pixel & 0x00FF_FFFF);
        }
    }

    fn draw_pair(sheet: &mut RgbImage, id: IconId, left: usize, top: usize, scale: usize) -> usize {
        let button = BUTTON_SIZE * scale;
        let inset = (BUTTON_SIZE - ICON_SIZE) / 2 * scale;
        draw(sheet, id, left, top + inset, scale);
        let button_left = left + ICON_SIZE * scale + GAP;
        fill(sheet, button_left, top, button, button, BUTTON_FACE);
        draw(sheet, id, button_left + inset, top + inset, scale);
        ICON_SIZE * scale + GAP + button
    }

    /// refid: 59
    #[test]
    #[ignore]
    fn preview() {
        let all = ALL;
        let pair_small = ICON_SIZE + GAP + BUTTON_SIZE;
        let pair_large = (ICON_SIZE + BUTTON_SIZE) * LARGE + GAP;
        let rows = all.len().div_ceil(PER_ROW);
        let width = (GAP + (pair_small + GAP) * all.len()).max(GAP + (pair_large + 2 * GAP) * PER_ROW);
        let height = GAP + BUTTON_SIZE + 2 * GAP + (BUTTON_SIZE * LARGE + GAP) * rows;
        let mut sheet = RgbImage::from_pixel(width as u32, height as u32, rgb(PANEL));

        for (position, id) in all.iter().enumerate() {
            draw_pair(&mut sheet, *id, GAP + (pair_small + GAP) * position, GAP, 1);
        }
        for (position, id) in all.iter().enumerate() {
            let left = GAP + (pair_large + 2 * GAP) * (position % PER_ROW);
            let top = GAP + BUTTON_SIZE + 2 * GAP + (BUTTON_SIZE * LARGE + GAP) * (position / PER_ROW);
            draw_pair(&mut sheet, *id, left, top, LARGE);
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        std::fs::create_dir_all(root.join("target")).unwrap();
        sheet.save(root.join("target/icons-preview.png")).unwrap();

        let step = ICON_SIZE * OVERVIEW_SCALE + 2 * GAP;
        let per_row = all.len().div_ceil(2);
        let mut overview = RgbImage::from_pixel((GAP + step * per_row - GAP) as u32, (2 * step) as u32, rgb(PANEL));
        for (position, id) in all.iter().enumerate() {
            draw(&mut overview, *id, GAP + step * (position % per_row), GAP + step * (position / per_row), OVERVIEW_SCALE);
        }
        overview.save(root.join("assets/icons-overview.png")).unwrap();
    }
}
