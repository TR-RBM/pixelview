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
}

const TRANSPARENT: u32 = 0x0000_0000;
const LIGHT: u32 = 0xFFE4_E7EC;
const MID: u32 = 0xFF9A_A3B2;
const DIM: u32 = 0xFF5A_6272;
const ACCENT: u32 = 0xFF5B_A4F5;
const WARM: u32 = 0xFFF2_B84B;
const BLACK: u32 = 0xFF00_0000;
const GRAY: u32 = 0xFF80_8080;
const WHITE: u32 = 0xFFFF_FFFF;
const CHECKER_DARK: u32 = 0xFFA0_A0A0;

const fn colour(key: u8) -> u32 {
    match key {
        b'.' => TRANSPARENT,
        b'W' => LIGHT,
        b'G' => MID,
        b'D' => DIM,
        b'B' => ACCENT,
        b'Y' => WARM,
        b'K' => BLACK,
        b'M' => GRAY,
        b'F' => WHITE,
        b'C' => CHECKER_DARK,
        _ => panic!("unknown palette key"),
    }
}

const fn pixels(rows: [&str; ICON_SIZE]) -> IconPixels {
    let mut out = [0u32; ICON_SIZE * ICON_SIZE];
    let mut y = 0;
    while y < ICON_SIZE {
        let row = rows[y].as_bytes();
        assert!(row.len() == ICON_SIZE, "an icon row must have 16 keys");
        let mut x = 0;
        while x < ICON_SIZE {
            out[y * ICON_SIZE + x] = colour(row[x]);
            x += 1;
        }
        y += 1;
    }
    out
}

const fn mirrored(source: &IconPixels) -> IconPixels {
    let mut out = [0u32; ICON_SIZE * ICON_SIZE];
    let mut y = 0;
    while y < ICON_SIZE {
        let mut x = 0;
        while x < ICON_SIZE {
            out[y * ICON_SIZE + x] = source[y * ICON_SIZE + ICON_SIZE - 1 - x];
            x += 1;
        }
        y += 1;
    }
    out
}

static OPTIONS: IconPixels = pixels([
    "................",
    "..........WWWW..",
    "..BBBBBBBWWWWWW.",
    ".BBBBBBBBWWWWWW.",
    ".BBBBBBBBWWWWWW.",
    "..BBBBBBBWWWWWW.",
    "..........WWWW..",
    "................",
    "................",
    "..GGGG..........",
    ".GGGGGGDDDDDDD..",
    ".GGGGGGDDDDDDDD.",
    ".GGGGGGDDDDDDDD.",
    ".GGGGGGDDDDDDD..",
    "..GGGG..........",
    "................",
]);

static ACTIONS: IconPixels = pixels([
    "................",
    ".........YY.....",
    "........YYY.....",
    ".......YYY......",
    "......YYYY......",
    ".....YYYY.......",
    "....YYYYY.......",
    "...YYYYYYYYY....",
    "....YYYYYYYYY...",
    ".......YYYYY....",
    ".......YYYY.....",
    "......YYYY......",
    "......YYY.......",
    ".....YYY........",
    ".....YY.........",
    "................",
]);

static SORT_BY: IconPixels = pixels([
    "................",
    "................",
    "...B...WW.......",
    "...B............",
    "...B............",
    "...B...WWWW.....",
    "...B............",
    "...B............",
    "...B...WWWWWW...",
    "...B............",
    "...B............",
    ".BBBBB.WWWWWWWW.",
    "..BBB...........",
    "...B............",
    "................",
    "................",
]);

static WINDOW_TITLE: IconPixels = pixels([
    "................",
    "................",
    ".GGGGGGGGGGGGGG.",
    ".G.BBBBBBB....G.",
    ".GGGGGGGGGGGGGG.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".GGGGGGGGGGGGGG.",
    "................",
    "................",
    "................",
]);

static BRIGHTNESS: IconPixels = pixels([
    ".......Y........",
    ".......Y........",
    "..Y.........Y...",
    "...Y.......Y....",
    "......YYY.......",
    ".....YYYYY......",
    "....YYYYYYY.....",
    "YY..YYYYYYY..YY.",
    "....YYYYYYY.....",
    ".....YYYYY......",
    "......YYY.......",
    "...Y.......Y....",
    "..Y.........Y...",
    ".......Y........",
    ".......Y........",
    "................",
]);

static CONTRAST: IconPixels = pixels([
    "................",
    "......WWWW......",
    "....WWWW..WW....",
    "...WWWWW....W...",
    "..WWWWWW.....W..",
    "..WWWWWW.....W..",
    ".WWWWWWW......W.",
    ".WWWWWWW......W.",
    ".WWWWWWW......W.",
    ".WWWWWWW......W.",
    "..WWWWWW.....W..",
    "..WWWWWW.....W..",
    "...WWWWW....W...",
    "....WWWW..WW....",
    "......WWWW......",
    "................",
]);

static EFFECTS: IconPixels = pixels([
    "................",
    "................",
    "...Y.......Y....",
    "..YYY......Y....",
    "...Y.....YYYYY..",
    "...........Y....",
    "...........Y....",
    "........W.......",
    ".......W........",
    "......W......Y..",
    ".....W......YYY.",
    "....W........Y..",
    "...W............",
    "..W.............",
    ".W..............",
    "................",
]);

static INTERVAL: IconPixels = pixels([
    "......WWW.......",
    ".......W........",
    ".....WWWWW......",
    "...WW.....WW....",
    "..W.........W...",
    "..W....B....W...",
    ".W.....B.....W..",
    ".W.....B.....W..",
    ".W.....BBBB..W..",
    ".W...........W..",
    ".W...........W..",
    "..W.........W...",
    "..W.........W...",
    "...WW.....WW....",
    ".....WWWWW......",
    "................",
]);

static TRANSPARENCY: IconPixels = pixels([
    "................",
    ".BBBBBBBBBBBBWW.",
    ".BBBBBBBBBBBBWW.",
    ".BBBBBBBBBBWWDD.",
    ".BBBBBBBBBBWWDD.",
    ".BBBBBBBBWWDDWW.",
    ".BBBBBBBBWWDDWW.",
    ".BBBBBBWWDDWWDD.",
    ".BBBBBBWWDDWWDD.",
    ".BBBBWWDDWWDDWW.",
    ".BBBBWWDDWWDDWW.",
    ".BBWWDDWWDDWWDD.",
    ".BBWWDDWWDDWWDD.",
    ".WWDDWWDDWWDDWW.",
    ".WWDDWWDDWWDDWW.",
    "................",
]);

static ALWAYS_ON_TOP_OFF: IconPixels = pixels([
    "................",
    "....GGGGGGG.....",
    ".....G...G......",
    ".....G...G......",
    ".....G...G......",
    ".....G...G......",
    "....G.....G.....",
    "...G.......G....",
    "..GGGGGGGGGGG...",
    ".......G........",
    ".......G........",
    ".......G........",
    ".......G........",
    ".......G........",
    "................",
    "................",
]);

static ALWAYS_ON_TOP_ON: IconPixels = pixels([
    "................",
    "....WWWWWWW.....",
    ".....WBBBW......",
    ".....WBBBW......",
    ".....WBBBW......",
    ".....WBBBW......",
    "....WBBBBBW.....",
    "...WBBBBBBBW....",
    "..WWWWWWWWWWW...",
    ".......W........",
    ".......W........",
    ".......W........",
    ".......W........",
    ".......W........",
    "................",
    "................",
]);

static SLIDESHOW_OFF: IconPixels = pixels([
    "...DDDDDDDDDD...",
    "................",
    ".GGGGGGGGGGGGGG.",
    "G..............G",
    "G.....G........G",
    "G.....GG.......G",
    "G.....G.G......G",
    "G.....G..G.....G",
    "G.....G...G....G",
    "G.....G..G.....G",
    "G.....G.G......G",
    "G.....GG.......G",
    "G.....G........G",
    "G..............G",
    ".GGGGGGGGGGGGGG.",
    "................",
]);

static SLIDESHOW_ON: IconPixels = pixels([
    "...GGGGGGGGGG...",
    "................",
    ".WWWWWWWWWWWWWW.",
    "W..............W",
    "W.....B........W",
    "W.....BB.......W",
    "W.....BBB......W",
    "W.....BBBB.....W",
    "W.....BBBBB....W",
    "W.....BBBB.....W",
    "W.....BBB......W",
    "W.....BB.......W",
    "W.....B........W",
    "W..............W",
    ".WWWWWWWWWWWWWW.",
    "................",
]);

static SHUFFLE_OFF: IconPixels = pixels([
    "................",
    "................",
    ".............G..",
    ".............GG.",
    "GGGG......GGGGGG",
    "....G....G...GG.",
    ".....G..G....G..",
    "......GG........",
    "......GG........",
    ".....G..G....G..",
    "....G....G...GG.",
    "GGGG......GGGGGG",
    ".............GG.",
    ".............G..",
    "................",
    "................",
]);

static SHUFFLE_ON: IconPixels = pixels([
    "................",
    "................",
    ".............B..",
    ".............BB.",
    "WWWW......WWWBBB",
    "....W....W...BB.",
    ".....W..W....B..",
    "......WW........",
    "......WW........",
    ".....W..W....B..",
    "....W....W...BB.",
    "WWWW......WWWBBB",
    ".............BB.",
    ".............B..",
    "................",
    "................",
]);

static REPEAT_OFF: IconPixels = pixels([
    "................",
    "................",
    "...........G....",
    "...........GG...",
    "..GGGGGGGGGGGG..",
    ".G.........GG...",
    ".G.........G....",
    ".G..............",
    "..............G.",
    "....G.........G.",
    "...GG.........G.",
    "..GGGGGGGGGGGG..",
    "...GG...........",
    "....G...........",
    "................",
    "................",
]);

static REPEAT_ON: IconPixels = pixels([
    "................",
    "................",
    "...........B....",
    "...........BB...",
    "..WWWWWWWWWBBB..",
    ".W.........BB...",
    ".W.........B....",
    ".W..............",
    "..............W.",
    "....B.........W.",
    "...BB.........W.",
    "..BBBWWWWWWWWW..",
    "...BB...........",
    "....B...........",
    "................",
    "................",
]);

static FULLSCREEN_OFF: IconPixels = pixels([
    "................",
    ".GGGGG....GGGGG.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    "................",
    "................",
    "................",
    "................",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".G............G.",
    ".GGGGG....GGGGG.",
    "................",
]);

static FULLSCREEN_ON: IconPixels = pixels([
    "................",
    ".WWWWW....WWWWW.",
    ".W............W.",
    ".W.BBBBBBBBBB.W.",
    ".W.BBBBBBBBBB.W.",
    ".W.BBBBBBBBBB.W.",
    "...BBBBBBBBBB...",
    "...BBBBBBBBBB...",
    "...BBBBBBBBBB...",
    "...BBBBBBBBBB...",
    ".W.BBBBBBBBBB.W.",
    ".W.BBBBBBBBBB.W.",
    ".W.BBBBBBBBBB.W.",
    ".W............W.",
    ".WWWWW....WWWWW.",
    "................",
]);

static FIT_TO_WINDOW: IconPixels = pixels([
    "................",
    ".WWWWWWWWWWWWWW.",
    ".W............W.",
    ".W.BBBB.......W.",
    ".W.BB.........W.",
    ".W.B.B........W.",
    ".W.B..B.......W.",
    ".W.....B......W.",
    ".W......B.....W.",
    ".W.......B..B.W.",
    ".W........B.B.W.",
    ".W.........BB.W.",
    ".W.......BBBB.W.",
    ".W............W.",
    ".WWWWWWWWWWWWWW.",
    "................",
]);

static ROTATE_RIGHT: IconPixels = pixels([
    "................",
    ".........W......",
    ".........WW.....",
    "......WWWWWW....",
    "....WW...WW.....",
    "...W.....W......",
    "...W............",
    "..W...BBBB......",
    "..W...BBBB...W..",
    "..W...BBBB...W..",
    "..W...BBBB...W..",
    "...W........W...",
    "...W........W...",
    "....WW....WW....",
    "......WWWW......",
    "................",
]);

static ROTATE_LEFT: IconPixels = mirrored(&ROTATE_RIGHT);

static SAVE: IconPixels = pixels([
    "................",
    ".WWWWWWWWWWWW...",
    ".W.BBBBBBBB..W..",
    ".W.BBBBB.BB...W.",
    ".W.BBBBB.BB...W.",
    ".W.BBBBBBBB...W.",
    ".W............W.",
    ".W............W.",
    ".W.WWWWWWWWWW.W.",
    ".W.W........W.W.",
    ".W.W.GGGGGG.W.W.",
    ".W.W........W.W.",
    ".W.W.GGGGGG.W.W.",
    ".W.W........W.W.",
    ".WWWWWWWWWWWWWW.",
    "................",
]);

static INVERT: IconPixels = pixels([
    "................",
    ".WWWWWWWWWWWWWW.",
    ".WWWWWWW......W.",
    ".WWWWWWW......W.",
    ".WWWWW..WW....W.",
    ".WWWW...WWW...W.",
    ".WWW....WWWW..W.",
    ".WWW....WWWW..W.",
    ".WWW....WWWW..W.",
    ".WWW....WWWW..W.",
    ".WWWW...WWW...W.",
    ".WWWWW..WW....W.",
    ".WWWWWWW......W.",
    ".WWWWWWW......W.",
    ".WWWWWWWWWWWWWW.",
    "................",
]);

static BACKGROUND_BLACK: IconPixels = pixels([
    "................",
    ".DDDDDDDDDDDDDD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DKKKKKKKKKKKKD.",
    ".DDDDDDDDDDDDDD.",
    "................",
]);

static BACKGROUND_GRAY: IconPixels = pixels([
    "................",
    ".DDDDDDDDDDDDDD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DMMMMMMMMMMMMD.",
    ".DDDDDDDDDDDDDD.",
    "................",
]);

static BACKGROUND_WHITE: IconPixels = pixels([
    "................",
    ".DDDDDDDDDDDDDD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DFFFFFFFFFFFFD.",
    ".DDDDDDDDDDDDDD.",
    "................",
]);

static BACKGROUND_CHECKERBOARD: IconPixels = pixels([
    "................",
    ".DDDDDDDDDDDDDD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DCCCCFFFFCCCCD.",
    ".DCCCCFFFFCCCCD.",
    ".DCCCCFFFFCCCCD.",
    ".DCCCCFFFFCCCCD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DFFFFCCCCFFFFD.",
    ".DDDDDDDDDDDDDD.",
    "................",
]);

static ARROW_UP: IconPixels = pixels([
    "................",
    "................",
    "................",
    "................",
    "................",
    ".......W........",
    "......WWW.......",
    ".....WWWWW......",
    "....WWWWWWW.....",
    "...WWWWWWWWW....",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
]);

static ARROW_DOWN: IconPixels = pixels([
    "................",
    "................",
    "................",
    "................",
    "................",
    "...WWWWWWWWW....",
    "....WWWWWWW.....",
    ".....WWWWW......",
    "......WWW.......",
    ".......W........",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
]);

static DROP_DOWN: IconPixels = pixels([
    "................",
    "................",
    "................",
    "................",
    "................",
    "...W.......W....",
    "....W.....W.....",
    ".....W...W......",
    "......W.W.......",
    ".......W........",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
]);

/// refid: 69
pub fn icon(id: IconId) -> &'static IconPixels {
    match id {
        IconId::Options => &OPTIONS,
        IconId::Actions => &ACTIONS,
        IconId::SortBy => &SORT_BY,
        IconId::WindowTitle => &WINDOW_TITLE,
        IconId::Brightness => &BRIGHTNESS,
        IconId::Contrast => &CONTRAST,
        IconId::Effects => &EFFECTS,
        IconId::Interval => &INTERVAL,
        IconId::Transparency => &TRANSPARENCY,
        IconId::AlwaysOnTopOff => &ALWAYS_ON_TOP_OFF,
        IconId::AlwaysOnTopOn => &ALWAYS_ON_TOP_ON,
        IconId::SlideshowOff => &SLIDESHOW_OFF,
        IconId::SlideshowOn => &SLIDESHOW_ON,
        IconId::ShuffleOff => &SHUFFLE_OFF,
        IconId::ShuffleOn => &SHUFFLE_ON,
        IconId::RepeatOff => &REPEAT_OFF,
        IconId::RepeatOn => &REPEAT_ON,
        IconId::FullscreenOff => &FULLSCREEN_OFF,
        IconId::FullscreenOn => &FULLSCREEN_ON,
        IconId::FitToWindow => &FIT_TO_WINDOW,
        IconId::RotateLeft => &ROTATE_LEFT,
        IconId::RotateRight => &ROTATE_RIGHT,
        IconId::Save => &SAVE,
        IconId::Invert => &INVERT,
        IconId::BackgroundBlack => &BACKGROUND_BLACK,
        IconId::BackgroundGray => &BACKGROUND_GRAY,
        IconId::BackgroundWhite => &BACKGROUND_WHITE,
        IconId::BackgroundCheckerboard => &BACKGROUND_CHECKERBOARD,
        IconId::ArrowUp => &ARROW_UP,
        IconId::ArrowDown => &ARROW_DOWN,
        IconId::DropDown => &DROP_DOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    const ALL: [IconId; 31] = [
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
    ];

    const TOGGLES: [(IconId, IconId); 5] = [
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

    #[test]
    fn the_list_holds_every_icon_in_enum_order() {
        assert_eq!(ALL.len(), IconId::DropDown as usize + 1);
        for (position, id) in ALL.iter().enumerate() {
            assert_eq!(*id as usize, position, "{id:?}");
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

    #[test]
    #[ignore]
    fn preview() {
        let pair_small = ICON_SIZE + GAP + BUTTON_SIZE;
        let pair_large = (ICON_SIZE + BUTTON_SIZE) * LARGE + GAP;
        let rows = ALL.len().div_ceil(PER_ROW);
        let width = (GAP + (pair_small + GAP) * ALL.len()).max(GAP + (pair_large + 2 * GAP) * PER_ROW);
        let height = GAP + BUTTON_SIZE + 2 * GAP + (BUTTON_SIZE * LARGE + GAP) * rows;
        let mut sheet = RgbImage::from_pixel(width as u32, height as u32, rgb(PANEL));

        for (position, id) in ALL.iter().enumerate() {
            draw_pair(&mut sheet, *id, GAP + (pair_small + GAP) * position, GAP, 1);
        }
        for (position, id) in ALL.iter().enumerate() {
            let left = GAP + (pair_large + 2 * GAP) * (position % PER_ROW);
            let top = GAP + BUTTON_SIZE + 2 * GAP + (BUTTON_SIZE * LARGE + GAP) * (position / PER_ROW);
            draw_pair(&mut sheet, *id, left, top, LARGE);
        }

        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&folder).unwrap();
        sheet.save(folder.join("icons-preview.png")).unwrap();
    }
}
