pub const ICON_SIZE: usize = 16;

pub type IconPixels = [u32; ICON_SIZE * ICON_SIZE];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconId {
    Options,
    Actions,
    SortBy,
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
}

static PLACEHOLDER: IconPixels = [0xFF80_8080; ICON_SIZE * ICON_SIZE];

/// refid: 3
pub fn icon(_id: IconId) -> &'static IconPixels {
    &PLACEHOLDER
}
