use crate::config::{Background, PANEL_WIDTH, Title, VOLUME_MAX};
use crate::icons::{ICON_SIZE, IconId, IconPixels, icon};
use crate::loader::SortBy;
use crate::render::{Rect, Target, blend_linear, fill};
use crate::text::{self, Text};
use crate::tone::Adjust;

pub const PANEL: u32 = 0x001E_2127;
pub const FACE: u32 = 0x0035_3B47;
pub const FACE_HOVER: u32 = 0x0045_4C5B;
pub const LINE: u32 = 0x004A_5263;
pub const TEXT: u32 = 0x00E4_E7EC;
pub const TEXT_DIM: u32 = 0x009A_A3B2;
pub const ACCENT: u32 = 0x005B_A4F5;

pub const INTERVAL_SLIDER_MIN_MS: u64 = 100;
pub const INTERVAL_SLIDER_MAX_MS: u64 = 600_000;
pub const INTERVAL_STEP_MS: u64 = 100;

const MARGIN: i32 = 8;
const PAD_LEFT: i32 = 16;
const PAD_RIGHT: i32 = 12;
const NAME_X: i32 = 38;
const CONTROL_X: i32 = 128;
const SLIDER_ROW: i32 = 28;
const BUTTON_ROW: i32 = 30;
const HEADING: i32 = 28;
const BUTTON: i32 = 20;
const TOGGLE_STEP: i32 = 21;
const BUTTON_STEP: i32 = 25;
const FIELD: i32 = 24;
const RESET_WIDTH: i32 = 56;
const KNOB: i32 = 6;
const EDGE_GRIP: i32 = 4;
const TIME_GAP: i32 = 6;
const SMALL: i32 = 6;
const NORMAL: i32 = 7;
const LARGE: i32 = 9;
const ABOUT_ROW: i32 = 22;
const NAME: &str = "pixelview";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle {
    AlwaysOnTop,
    Slideshow,
    Shuffle,
    Repeat,
    Fullscreen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    FitToWindow,
    RotateLeft,
    RotateRight,
    Save,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slider {
    Position,
    Volume,
    Brightness,
    Contrast,
    Interval,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Panel,
    PanelEdge,
    Play,
    Pause,
    Mute,
    TimeBar,
    /// refid: 365
    BarPlay,
    BarPause,
    Toggle(Toggle),
    Action(Action),
    SortField,
    SortChoice(SortBy),
    TitleField,
    TitleChoice(Title),
    Reset,
    Slider(Slider),
    Invert,
    IntervalField,
    PickerUp(usize),
    PickerDown(usize),
    PickerValue(usize),
    PickerOk,
    Picker,
    Background(Background),
    DialogOpen,
    DialogCancel,
    Dialog,
}

impl Hit {
    pub fn tooltip(self) -> Option<&'static str> {
        Some(match self {
            Hit::Play | Hit::BarPlay => "Play (Space)",
            Hit::Pause | Hit::BarPause => "Pause (Space)",
            Hit::Mute => "Mute (M)",
            Hit::Toggle(Toggle::AlwaysOnTop) => "Always on Top",
            Hit::Toggle(Toggle::Slideshow) => "Slideshow (F5)",
            Hit::Toggle(Toggle::Shuffle) => "Shuffle",
            Hit::Toggle(Toggle::Repeat) => "Repeat",
            Hit::Toggle(Toggle::Fullscreen) => "Fullscreen (F11)",
            Hit::Action(Action::FitToWindow) => "Fit to Window (C)",
            Hit::Action(Action::RotateLeft) => "Rotate Left (Shift+R)",
            Hit::Action(Action::RotateRight) => "Rotate Right (R)",
            Hit::Action(Action::Save) => "Save (Ctrl+S)",
            Hit::Invert => "Invert",
            Hit::Background(background) => background.label(),
            _ => return None,
        })
    }
}

/// refid: 158
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picker {
    pub values: [u64; 4],
    pub focus: Option<usize>,
    /// refid: 159
    pub fresh: bool,
}

const PICKER_LIMITS: [u64; 4] = [u64::MAX / 3_600_000, 59, 59, 999];
const PICKER_NAMES: [&str; 4] = ["Hours", "Minutes", "Seconds", "Milliseconds"];
const PICKER_UNITS: [&str; 4] = ["h", "min", "s", "ms"];

impl Picker {
    pub fn new(interval_ms: u64) -> Picker {
        Picker {
            values: [interval_ms / 3_600_000, interval_ms / 60_000 % 60, interval_ms / 1000 % 60, interval_ms % 1000],
            focus: None,
            fresh: true,
        }
    }

    pub fn interval_ms(&self) -> u64 {
        self.values[0]
            .saturating_mul(3_600_000)
            .saturating_add(self.values[1] * 60_000 + self.values[2] * 1000 + self.values[3])
    }

    pub fn step(&mut self, field: usize, up: bool) {
        let limit = PICKER_LIMITS[field];
        let value = self.values[field];
        self.values[field] = match (up, value) {
            (true, value) if value >= limit => 0,
            (true, value) => value + 1,
            (false, 0) => if field == 0 { 0 } else { limit },
            (false, value) => value - 1,
        };
        self.focus = Some(field);
        self.fresh = true;
    }

    pub fn type_digit(&mut self, digit: u64) {
        let Some(field) = self.focus else { return };
        let base = if self.fresh { 0 } else { self.values[field] };
        let value = base.saturating_mul(10).saturating_add(digit);
        self.values[field] = if value > PICKER_LIMITS[field] { digit.min(PICKER_LIMITS[field]) } else { value };
        self.fresh = false;
    }

    pub fn erase_digit(&mut self) {
        if let Some(field) = self.focus {
            self.values[field] /= 10;
            self.fresh = false;
        }
    }

    pub fn focus_next(&mut self) {
        self.focus = Some(self.focus.map_or(0, |field| (field + 1) % 4));
        self.fresh = true;
    }
}

pub fn format_interval(interval_ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        interval_ms / 3_600_000,
        interval_ms / 60_000 % 60,
        interval_ms / 1000 % 60,
        interval_ms % 1000
    )
}

fn interval_ratio() -> f64 {
    INTERVAL_SLIDER_MAX_MS as f64 / INTERVAL_SLIDER_MIN_MS as f64
}

/// refid: 160
pub fn interval_to_position(interval_ms: u64) -> f64 {
    let clamped = interval_ms.clamp(INTERVAL_SLIDER_MIN_MS, INTERVAL_SLIDER_MAX_MS);
    (clamped as f64 / INTERVAL_SLIDER_MIN_MS as f64).ln() / interval_ratio().ln()
}

pub fn position_to_interval(position: f64) -> u64 {
    let exact = INTERVAL_SLIDER_MIN_MS as f64 * interval_ratio().powf(position.clamp(0.0, 1.0));
    let stepped = (exact / INTERVAL_STEP_MS as f64).round() as u64 * INTERVAL_STEP_MS;
    stepped.clamp(INTERVAL_SLIDER_MIN_MS, INTERVAL_SLIDER_MAX_MS)
}

/// refid: 322
pub fn format_time(seconds: f64, long: bool) -> String {
    let whole = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if long || hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// refid: 323
pub fn playback_time(time: f64, duration: Option<f64>) -> (String, String) {
    let long = duration.is_some_and(|duration| duration >= 3600.0);
    let position = format_time(time, long);
    match duration {
        Some(duration) => (position, format_time(duration, long)),
        None => (position, String::new()),
    }
}

pub fn adjust_to_position(value: i32) -> f64 {
    f64::from(value + 100) / 200.0
}

pub fn position_to_adjust(position: f64) -> i32 {
    (position.clamp(0.0, 1.0) * 200.0).round() as i32 - 100
}

/// refid: 324
#[derive(Clone, PartialEq, Debug)]
pub struct VideoValues {
    pub playing: bool,
    pub time: f64,
    pub duration: Option<f64>,
    pub volume: u32,
    pub mute: bool,
}

impl VideoValues {
    fn position(&self) -> f64 {
        match self.duration {
            Some(duration) if duration > 0.0 => (self.time / duration).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }
}

pub struct Values {
    pub video: Option<VideoValues>,
    pub always_on_top: bool,
    pub slideshow: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub fullscreen: bool,
    pub sort_by: SortBy,
    pub adjust: Adjust,
    pub interval_ms: u64,
    pub background: Background,
    pub panel_width: u32,
    pub title: Title,
    pub open_list: Option<List>,
    pub picker: Option<Picker>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    SortBy,
    WindowTitle,
}

enum Kind {
    IconButton { icon: IconId, marked: bool },
    TextButton { text: &'static str, strong: bool },
    Slider { position: f64 },
    Field { text: String, drop_down: bool, active: bool },
    Choice { text: &'static str, chosen: bool },
    PickerValue { text: String, focused: bool },
    Frame,
}

struct Widget {
    rect: Rect,
    hit: Hit,
    kind: Kind,
}

enum Label {
    Heading { text: &'static str, x: i32, baseline: i32 },
    Text { text: String, x: i32, baseline: i32, size: i32, bold: bool, colour: u32 },
    Row { icon: IconId, text: &'static str, row: Rect },
    Small { text: &'static str, rect: Rect },
    Large { text: &'static str, rect: Rect },
    Line { rect: Rect },
}

pub struct Layout {
    pub panel: Rect,
    scale: i32,
    widgets: Vec<Widget>,
    labels: Vec<Label>,
}

struct Builder {
    origin_x: i32,
    origin_y: i32,
    scale: i32,
    width: i32,
    y: i32,
    widgets: Vec<Widget>,
    labels: Vec<Label>,
}

impl Builder {
    fn rect(&self, x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect::new(self.origin_x + x * self.scale, self.origin_y + y * self.scale, width * self.scale, height * self.scale)
    }

    fn control_width(&self) -> i32 {
        self.width - CONTROL_X - PAD_RIGHT
    }

    fn heading(&mut self, text: &'static str) {
        let baseline = self.origin_y + (self.y + 18) * self.scale;
        self.labels.push(Label::Heading { text, x: self.origin_x + PAD_LEFT * self.scale, baseline });
        self.y += HEADING;
    }

    fn row(&mut self, icon: IconId, text: &'static str, height: i32) -> i32 {
        let row = self.rect(0, self.y, self.width, height);
        self.labels.push(Label::Row { icon, text, row });
        let top = self.y;
        self.y += height;
        top
    }

    fn separator(&mut self, before: i32, after: i32) {
        let rect = self.rect(PAD_LEFT, self.y + before, self.width - PAD_LEFT - PAD_RIGHT, 1);
        let rect = Rect { y1: rect.y0 + 1, ..rect };
        self.labels.push(Label::Line { rect });
        self.y += before + 1 + after;
    }

    fn buttons(&mut self, top: i32, step: i32, buttons: &[(IconId, Hit, bool)]) {
        for (index, (icon, hit, marked)) in buttons.iter().enumerate() {
            let rect = self.rect(CONTROL_X + index as i32 * step, top + (BUTTON_ROW - BUTTON) / 2, BUTTON, BUTTON);
            self.widgets.push(Widget { rect, hit: *hit, kind: Kind::IconButton { icon: *icon, marked: *marked } });
        }
    }

    fn list_field(&mut self, top: i32, hit: Hit, text: &'static str, open: bool) -> Rect {
        let rect = self.rect(CONTROL_X, top + (BUTTON_ROW - FIELD) / 2, self.control_width(), FIELD);
        self.widgets.push(Widget { rect, hit, kind: Kind::Field { text: text.to_string(), drop_down: true, active: open } });
        rect
    }

    fn choices(&mut self, field: Rect, choices: impl Iterator<Item = (Hit, &'static str, bool)>) {
        for (index, (hit, text, chosen)) in choices.enumerate() {
            let rect = Rect {
                y0: field.y1 + index as i32 * FIELD * self.scale,
                y1: field.y1 + (index as i32 + 1) * FIELD * self.scale,
                ..field
            };
            self.widgets.push(Widget { rect, hit, kind: Kind::Choice { text, chosen } });
        }
    }

    fn slider(&mut self, top: i32, slider: Slider, position: f64) {
        let rect = self.rect(CONTROL_X, top, self.control_width(), SLIDER_ROW);
        self.widgets.push(Widget { rect, hit: Hit::Slider(slider), kind: Kind::Slider { position } });
    }

    fn video(&mut self, video: &VideoValues) {
        self.heading("Video");
        self.y -= 1;
        let top = self.row(IconId::Playback, "Playback", BUTTON_ROW);
        let (icon, hit) = if video.playing { (IconId::Pause, Hit::Pause) } else { (IconId::Play, Hit::Play) };
        self.buttons(top, BUTTON_STEP, &[(icon, hit, false)]);
        let room = self.control_width() - BUTTON - TIME_GAP;
        let (position, length) = playback_time(video.time, video.duration);
        let spaced = format!("{position} / {length}");
        let choices = [(spaced.clone(), NORMAL), (spaced, SMALL), (format!("{position}/{length}"), SMALL)];
        let (text, size) = match length.is_empty() {
            true => (position, NORMAL),
            false => choices.into_iter().find(|(text, size)| text::width(text, *size) <= room).unwrap_or((position, SMALL)),
        };
        let baseline = self.origin_y + (top * 2 + BUTTON_ROW) * self.scale / 2 + text::cap_height(size * self.scale) / 2;
        let x = self.origin_x + (CONTROL_X + BUTTON + TIME_GAP) * self.scale;
        self.labels.push(Label::Text { text, x, baseline, size, bold: false, colour: TEXT });
        let top = self.row(IconId::Volume, "Volume", BUTTON_ROW);
        let width = self.control_width() - BUTTON - TIME_GAP;
        let rect = self.rect(CONTROL_X, top, width, BUTTON_ROW);
        let position = f64::from(video.volume.min(VOLUME_MAX)) / f64::from(VOLUME_MAX);
        self.widgets.push(Widget { rect, hit: Hit::Slider(Slider::Volume), kind: Kind::Slider { position } });
        let mute = self.rect(CONTROL_X + width + TIME_GAP, top + (BUTTON_ROW - BUTTON) / 2, BUTTON, BUTTON);
        let icon = if video.mute { IconId::MuteOn } else { IconId::MuteOff };
        self.widgets.push(Widget { rect: mute, hit: Hit::Mute, kind: Kind::IconButton { icon, marked: video.mute } });
        self.separator(6, 5);
    }

    /// The name of the program and beside it its version, the commit it was built from.
    fn about(&mut self) {
        let baseline = self.origin_y + (self.y * 2 + ABOUT_ROW) * self.scale / 2 + text::cap_height(NORMAL * self.scale) / 2;
        let x = self.origin_x + PAD_LEFT * self.scale;
        self.labels.push(Label::Text { text: NAME.into(), x, baseline, size: NORMAL, bold: true, colour: TEXT });
        let x = x + text::width(&format!("{NAME} "), NORMAL * self.scale);
        self.labels.push(Label::Text { text: crate::VERSION.into(), x, baseline, size: NORMAL, bold: false, colour: TEXT_DIM });
        self.y += ABOUT_ROW;
    }
}

pub fn panel_width_limits(window_width: u32, scale: i32) -> (u32, u32) {
    let most = (window_width as i32 / scale - 2 * MARGIN).max(PANEL_WIDTH as i32) as u32;
    (PANEL_WIDTH, most)
}

impl Layout {
    pub fn new(values: &Values, window_width: u32, scale: i32) -> Layout {
        let (least, most) = panel_width_limits(window_width, scale);
        let width = values.panel_width.clamp(least, most) as i32;
        let origin_x = window_width as i32 - (MARGIN + width) * scale;
        let origin_y = MARGIN * scale;
        let mut b = Builder { origin_x, origin_y, scale, width, y: 6, widgets: Vec::new(), labels: Vec::new() };

        b.about();
        b.separator(2, 5);
        if let Some(video) = &values.video {
            b.video(video);
        }
        b.heading("General");
        b.y -= 1;
        let top = b.row(IconId::Options, "Options", BUTTON_ROW);
        let pick = |on: bool, on_icon: IconId, off_icon: IconId| if on { on_icon } else { off_icon };
        b.buttons(top, TOGGLE_STEP, &[
            (pick(values.always_on_top, IconId::AlwaysOnTopOn, IconId::AlwaysOnTopOff), Hit::Toggle(Toggle::AlwaysOnTop), values.always_on_top),
            (pick(values.slideshow, IconId::SlideshowOn, IconId::SlideshowOff), Hit::Toggle(Toggle::Slideshow), values.slideshow),
            (pick(values.shuffle, IconId::ShuffleOn, IconId::ShuffleOff), Hit::Toggle(Toggle::Shuffle), values.shuffle),
            (pick(values.repeat, IconId::RepeatOn, IconId::RepeatOff), Hit::Toggle(Toggle::Repeat), values.repeat),
            (pick(values.fullscreen, IconId::FullscreenOn, IconId::FullscreenOff), Hit::Toggle(Toggle::Fullscreen), values.fullscreen),
        ]);
        let top = b.row(IconId::Actions, "Actions", BUTTON_ROW);
        b.buttons(top, BUTTON_STEP, &[
            (IconId::FitToWindow, Hit::Action(Action::FitToWindow), false),
            (IconId::RotateLeft, Hit::Action(Action::RotateLeft), false),
            (IconId::RotateRight, Hit::Action(Action::RotateRight), false),
            (IconId::Save, Hit::Action(Action::Save), false),
        ]);
        let top = b.row(IconId::SortBy, "Sort By", BUTTON_ROW);
        let sort_field = b.list_field(top, Hit::SortField, values.sort_by.label(), values.open_list == Some(List::SortBy));
        let top = b.row(IconId::WindowTitle, "Window Title", BUTTON_ROW);
        let title_field = b.list_field(top, Hit::TitleField, values.title.label(), values.open_list == Some(List::WindowTitle));
        b.separator(6, 5);

        let reset = b.rect(b.width - PAD_RIGHT - RESET_WIDTH, b.y + 2, RESET_WIDTH, FIELD);
        b.widgets.push(Widget { rect: reset, hit: Hit::Reset, kind: Kind::TextButton { text: "Reset", strong: false } });
        b.heading("Adjustments");
        let top = b.row(IconId::Brightness, "Brightness", SLIDER_ROW);
        b.slider(top, Slider::Brightness, adjust_to_position(values.adjust.brightness));
        let top = b.row(IconId::Contrast, "Contrast", SLIDER_ROW);
        b.slider(top, Slider::Contrast, adjust_to_position(values.adjust.contrast));
        b.separator(4, 2);

        let top = b.row(IconId::Effects, "Effects", BUTTON_ROW);
        b.buttons(top, BUTTON_STEP, &[(IconId::Invert, Hit::Invert, values.adjust.invert)]);
        b.separator(5, 5);

        b.heading("Slideshow");
        let top = b.row(IconId::Interval, "Interval", SLIDER_ROW);
        b.slider(top, Slider::Interval, interval_to_position(values.interval_ms));
        let field = b.rect(CONTROL_X, b.y, b.control_width(), FIELD);
        b.widgets.push(Widget {
            rect: field,
            hit: Hit::IntervalField,
            kind: Kind::Field { text: format_interval(values.interval_ms), drop_down: false, active: values.picker.is_some() },
        });
        b.y += FIELD;
        if let Some(picker) = &values.picker {
            b.y += 6;
            b.picker(picker);
        }
        b.separator(10, 4);

        let top = b.row(IconId::Transparency, "Transparency", BUTTON_ROW);
        let chosen = |background: Background| values.background == background;
        b.buttons(top, BUTTON_STEP, &[
            (IconId::BackgroundBlack, Hit::Background(Background::Black), chosen(Background::Black)),
            (IconId::BackgroundGray, Hit::Background(Background::Gray), chosen(Background::Gray)),
            (IconId::BackgroundWhite, Hit::Background(Background::White), chosen(Background::White)),
            (IconId::BackgroundCheckerboard, Hit::Background(Background::Checkerboard), chosen(Background::Checkerboard)),
        ]);
        b.y += 9;

        match values.open_list {
            Some(List::SortBy) => {
                b.choices(sort_field, SortBy::ALL.into_iter().map(|choice| (Hit::SortChoice(choice), choice.label(), choice == values.sort_by)));
            }
            Some(List::WindowTitle) => {
                b.choices(title_field, Title::ALL.into_iter().map(|choice| (Hit::TitleChoice(choice), choice.label(), choice == values.title)));
            }
            None => {}
        }

        let panel = Rect::new(origin_x, origin_y, width * scale, b.y * scale);
        Layout { panel, scale, widgets: b.widgets, labels: b.labels }
    }

    /// refid: 161
    pub fn hover_area(&self) -> Rect {
        Rect { x0: self.panel.x0 - EDGE_GRIP * self.scale, y0: 0, x1: self.panel.x1 + MARGIN * self.scale, y1: self.panel.y1 }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if let Some(widget) = self.widgets.iter().rev().find(|widget| !matches!(widget.kind, Kind::Frame) && widget.rect.contains(x, y)) {
            return Some(widget.hit);
        }
        let grip = Rect { x0: self.panel.x0 - EDGE_GRIP * self.scale, x1: self.panel.x0 + EDGE_GRIP * self.scale, ..self.panel };
        if grip.contains(x, y) {
            return Some(Hit::PanelEdge);
        }
        if let Some(widget) = self.widgets.iter().find(|widget| matches!(widget.kind, Kind::Frame) && widget.rect.contains(x, y)) {
            return Some(widget.hit);
        }
        self.panel.contains(x, y).then_some(Hit::Panel)
    }

    pub fn slider_position(&self, slider: Slider, x: f64) -> Option<f64> {
        let widget = self.widgets.iter().find(|widget| widget.hit == Hit::Slider(slider))?;
        let (from, to) = knob_range(widget.rect, self.scale);
        Some(((x - f64::from(from)) / f64::from(to - from)).clamp(0.0, 1.0))
    }

    pub fn width_for_edge(&self, x: f64, window_width: u32) -> u32 {
        let width = (f64::from(self.panel.x1) - x) / f64::from(self.scale);
        let (least, most) = panel_width_limits(window_width, self.scale);
        (width.round() as i64).clamp(i64::from(least), i64::from(most)) as u32
    }

    pub fn draw(&self, target: &mut Target, clip: Rect, text: &mut Text, hover: Option<Hit>, pressed: Option<Hit>) {
        let s = self.scale;
        fill(target, self.panel.intersect(clip), PANEL);
        outline(target, clip, self.panel, LINE, s);
        for label in &self.labels {
            match label {
                Label::Heading { text: heading, x, baseline } => {
                    text.draw(target, clip, *x, *baseline, heading, NORMAL * s, true, TEXT);
                }
                Label::Text { text: value, x, baseline, size, bold, colour } => {
                    text.draw(target, clip, *x, *baseline, value, size * s, *bold, *colour);
                }
                Label::Row { icon: id, text: name, row } => {
                    let icon_y = row.y0 + (row.height() - ICON_SIZE as i32 * s) / 2;
                    blit(target, clip, row.x0 + PAD_LEFT * s, icon_y, icon(*id), s);
                    let baseline = row.y0 + (row.height() + text::cap_height(NORMAL * s)) / 2;
                    text.draw(target, clip, row.x0 + NAME_X * s, baseline, name, NORMAL * s, false, TEXT);
                }
                Label::Small { text: caption, rect } => {
                    text.draw_centred(target, clip, *rect, caption, SMALL * s, false, TEXT_DIM);
                }
                Label::Large { text: mark, rect } => {
                    text.draw_centred(target, clip, *rect, mark, LARGE * s, true, TEXT);
                }
                Label::Line { rect } => fill(target, rect.intersect(clip), LINE),
            }
        }
        for widget in &self.widgets {
            let hovered = hover == Some(widget.hit);
            let down = hovered && pressed == Some(widget.hit);
            let face = if down { LINE } else if hovered { FACE_HOVER } else { FACE };
            let rect = widget.rect;
            match &widget.kind {
                Kind::IconButton { icon: id, marked } => {
                    fill(target, rect.intersect(clip), face);
                    if *marked {
                        outline(target, clip, rect, ACCENT, s);
                    }
                    let offset = (rect.width() - ICON_SIZE as i32 * s) / 2;
                    blit(target, clip, rect.x0 + offset, rect.y0 + offset, icon(*id), s);
                }
                Kind::TextButton { text: caption, strong } => {
                    fill(target, rect.intersect(clip), face);
                    outline(target, clip, rect, if *strong { ACCENT } else { LINE }, s);
                    text.draw_centred(target, clip, rect, caption, NORMAL * s, *strong, TEXT);
                }
                Kind::Slider { position } => {
                    draw_slider(target, clip, rect, *position, hovered || pressed == Some(widget.hit), s);
                }
                Kind::Field { text: value, drop_down, active } => {
                    fill(target, rect.intersect(clip), face);
                    outline(target, clip, rect, if *active { ACCENT } else { LINE }, s);
                    let baseline = rect.y0 + (rect.height() + text::cap_height(NORMAL * s)) / 2;
                    let room = rect.width() - if *drop_down { (ICON_SIZE as i32 + 8) * s } else { 8 * s };
                    let shown = text::keep_end(value, (room / (NORMAL * s)).max(1) as usize);
                    if *drop_down {
                        text.draw(target, clip, rect.x0 + 6 * s, baseline, &shown, NORMAL * s, false, TEXT);
                        let arrow_y = rect.y0 + (rect.height() - ICON_SIZE as i32 * s) / 2;
                        blit(target, clip, rect.x1 - (ICON_SIZE as i32 + 3) * s, arrow_y, icon(IconId::DropDown), s);
                    } else {
                        text.draw_centred(target, clip, rect, &shown, NORMAL * s, false, TEXT);
                    }
                }
                Kind::Choice { text: choice, chosen } => {
                    fill(target, rect.intersect(clip), if hovered { FACE_HOVER } else { FACE });
                    outline(target, clip, rect, LINE, s);
                    let baseline = rect.y0 + (rect.height() + text::cap_height(NORMAL * s)) / 2;
                    let colour = if *chosen { ACCENT } else { TEXT };
                    text.draw(target, clip, rect.x0 + 6 * s, baseline, choice, NORMAL * s, *chosen, colour);
                }
                Kind::PickerValue { text: value, focused } => {
                    fill(target, rect.intersect(clip), face);
                    outline(target, clip, rect, if *focused { ACCENT } else { LINE }, s);
                    let size = if text::width(value, LARGE * s) + 4 * s <= rect.width() { LARGE } else { NORMAL };
                    let shown = text::keep_end(value, (rect.width() / (size * s)).max(1) as usize);
                    text.draw_centred(target, clip, rect, &shown, size * s, true, TEXT);
                }
                Kind::Frame => outline(target, clip, rect, LINE, s),
            }
        }
    }
}

impl Builder {
    fn picker(&mut self, picker: &Picker) {
        const GAP: i32 = 10;
        const CAPTION: i32 = 14;
        const ARROW: i32 = 16;
        const VALUE: i32 = 28;
        let inner = self.width - PAD_LEFT - PAD_RIGHT - 12;
        let column = (inner - 3 * GAP) / 4;
        let left = PAD_LEFT + 6 + (inner - 4 * column - 3 * GAP) / 2;
        let top = self.y;
        let names = if text::width(PICKER_NAMES[3], SMALL) <= column + GAP - 2 { PICKER_NAMES } else { PICKER_UNITS };
        let height = 6 + CAPTION + ARROW + VALUE + ARROW + 6 + FIELD + 6;
        let frame = self.rect(PAD_LEFT, top, self.width - PAD_LEFT - PAD_RIGHT, height);
        self.widgets.push(Widget { rect: frame, hit: Hit::Picker, kind: Kind::Frame });
        let value_top = top + 6 + CAPTION + ARROW;
        for (field, name) in names.into_iter().enumerate() {
            let x = left + field as i32 * (column + GAP);
            let caption = self.rect(x - GAP / 2, top + 6, column + GAP, CAPTION);
            self.labels.push(Label::Small { text: name, rect: caption });
            let arrow_x = x + (column - BUTTON) / 2;
            let up = self.rect(arrow_x, top + 6 + CAPTION, BUTTON, ARROW);
            self.widgets.push(Widget { rect: up, hit: Hit::PickerUp(field), kind: Kind::IconButton { icon: IconId::ArrowUp, marked: false } });
            let value = self.rect(x, value_top, column, VALUE);
            let digits = if field == 3 { format!("{:03}", picker.values[field]) } else { format!("{:02}", picker.values[field]) };
            self.widgets.push(Widget {
                rect: value,
                hit: Hit::PickerValue(field),
                kind: Kind::PickerValue { text: digits, focused: picker.focus == Some(field) },
            });
            let down = self.rect(arrow_x, value_top + VALUE, BUTTON, ARROW);
            self.widgets.push(Widget { rect: down, hit: Hit::PickerDown(field), kind: Kind::IconButton { icon: IconId::ArrowDown, marked: false } });
            if field < 3 {
                let mark = self.rect(x + column, value_top, GAP, VALUE);
                self.labels.push(Label::Large { text: if field == 2 { "." } else { ":" }, rect: mark });
            }
        }
        let ok = self.rect(self.width - PAD_RIGHT - 6 - RESET_WIDTH, value_top + VALUE + ARROW + 6, RESET_WIDTH, FIELD);
        self.widgets.push(Widget { rect: ok, hit: Hit::PickerOk, kind: Kind::TextButton { text: "OK", strong: true } });
        self.y += height;
    }
}

fn knob_range(rect: Rect, scale: i32) -> (i32, i32) {
    (rect.x0 + KNOB * scale, rect.x1 - KNOB * scale)
}

fn draw_slider(target: &mut Target, clip: Rect, rect: Rect, position: f64, lit: bool, scale: i32) {
    let (from, to) = knob_range(rect, scale);
    let middle = (rect.y0 + rect.y1) / 2;
    let knob_x = from + (f64::from(to - from) * position).round() as i32;
    let track = Rect { x0: rect.x0, y0: middle - scale, x1: rect.x1, y1: middle + scale };
    fill(target, track.intersect(clip), LINE);
    fill(target, Rect { x1: knob_x, ..track }.intersect(clip), ACCENT);
    disc(target, clip, knob_x, middle, KNOB * scale, if lit { TEXT } else { ACCENT });
}

/// refid: 350
pub struct TimeBar {
    pub rect: Rect,
    button: Rect,
    playing: bool,
    track: Rect,
    scale: i32,
    position: f64,
    time: String,
    length: String,
    duration: Option<f64>,
}

const BAR_HEIGHT: i32 = BUTTON_ROW;
const BAR_PAD: i32 = PAD_RIGHT;
/// refid: 351
const BAR_LABEL: i32 = 20;
const BAR_LABEL_GAP: i32 = 4;
/// refid: 352
const BAR_TRACK_MIN: i32 = 2 * KNOB + 8;

impl TimeBar {
    pub fn new(video: &VideoValues, window_width: u32, window_height: u32, panel: Option<Rect>, scale: i32) -> TimeBar {
        let s = scale;
        let y1 = window_height as i32 - MARGIN * s;
        let y0 = y1 - BAR_HEIGHT * s;
        let x0 = MARGIN * s;
        let mut x1 = window_width as i32 - MARGIN * s;
        if let Some(panel) = panel.filter(|panel| panel.y1 + MARGIN * s > y0) {
            x1 = x1.min(panel.x0 - MARGIN * s);
        }
        let x1 = x1.max(x0);
        let inset = (BAR_HEIGHT - BUTTON) / 2 * s;
        let button = Rect::new(x0 + inset, y0 + inset, BUTTON * s, BUTTON * s);
        let button = if button.x1 + inset <= x1 { button } else { Rect { x1: x0 + inset, ..button } };
        let (time, length) = playback_time(video.time, video.duration);
        let text_width = text::width(&time, NORMAL * s).max(text::width(&length, NORMAL * s));
        let track = Rect { x0: button.x1 + 2 * TIME_GAP * s + text_width, y0, x1: x1 - (BAR_PAD + TIME_GAP) * s - text_width, y1 };
        let track = if video.duration.is_some() && track.width() >= BAR_TRACK_MIN * s { track } else { Rect::default() };
        let rect = Rect { x0, y0, x1, y1 };
        TimeBar { rect, button, playing: video.playing, track, scale, position: video.position(), time, length, duration: video.duration }
    }

    /// refid: 353
    pub fn area(&self, window_width: u32) -> Rect {
        Rect { x0: 0, y0: self.rect.y0 - (BAR_LABEL + BAR_LABEL_GAP) * self.scale, x1: window_width as i32, y1: self.rect.y1 }
    }

    fn button_hit(&self) -> Hit {
        if self.playing { Hit::BarPause } else { Hit::BarPlay }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if self.button.contains(x, y) {
            Some(self.button_hit())
        } else if self.track.contains(x, y) {
            Some(Hit::Slider(Slider::Position))
        } else {
            self.rect.contains(x, y).then_some(Hit::TimeBar)
        }
    }

    pub fn position_at(&self, x: f64) -> f64 {
        let (from, to) = knob_range(self.track, self.scale);
        ((x - f64::from(from)) / f64::from((to - from).max(1))).clamp(0.0, 1.0)
    }

    pub fn time_at(&self, x: f64) -> Option<f64> {
        Some(self.position_at(x) * self.duration?)
    }

    /// refid: 354
    pub fn draw(&self, target: &mut Target, clip: Rect, text: &mut Text, pointer: Option<f64>, hover: Option<Hit>, pressed: Option<Hit>) {
        let s = self.scale;
        let track = Some(Hit::Slider(Slider::Position));
        let lit = hover == track || pressed == track;
        let pointer = pointer.filter(|_| lit);
        let inside = clip.intersect(self.rect);
        fill(target, inside, PANEL);
        outline(target, clip, self.rect, LINE, s);
        if !self.button.is_empty() {
            let hit = self.button_hit();
            let hovered = hover == Some(hit);
            let face = if hovered && pressed == Some(hit) { LINE } else if hovered { FACE_HOVER } else { FACE };
            fill(target, self.button.intersect(inside), face);
            let icon_id = if self.playing { IconId::Pause } else { IconId::Play };
            let offset = (self.button.width() - ICON_SIZE as i32 * s) / 2;
            blit(target, inside, self.button.x0 + offset, self.button.y0 + offset, icon(icon_id), s);
        }
        let baseline = (self.rect.y0 + self.rect.y1 + text::cap_height(NORMAL * s)) / 2;
        let time_x = self.button.x1 + TIME_GAP * s;
        let time_end = time_x + text::width(&self.time, NORMAL * s);
        if time_end <= self.rect.x1 - BAR_PAD * s {
            text.draw(target, inside, time_x, baseline, &self.time, NORMAL * s, false, TEXT);
        }
        let length_x = self.rect.x1 - BAR_PAD * s - text::width(&self.length, NORMAL * s);
        if length_x >= time_end + TIME_GAP * s {
            text.draw(target, inside, length_x, baseline, &self.length, NORMAL * s, false, TEXT_DIM);
        }
        if self.track.is_empty() {
            return;
        }
        draw_slider(target, inside, self.track, self.position, lit, s);
        if let Some((x, seconds)) = pointer.and_then(|x| Some((x, self.time_at(x)?))) {
            let long = self.duration.is_some_and(|duration| duration >= 3600.0);
            let label = format_time(seconds, long);
            let width = text::width(&label, NORMAL * s) + 12 * s;
            let (from, to) = knob_range(self.track, s);
            let centre = (x.round() as i32).clamp(from, to);
            let left = (centre - width / 2).clamp(0, (target.width as i32 - width).max(0));
            let rect = Rect::new(left, self.rect.y0 - (BAR_LABEL + BAR_LABEL_GAP) * s, width, BAR_LABEL * s);
            fill(target, rect.intersect(clip), PANEL);
            outline(target, clip, rect, LINE, s);
            text.draw_centred(target, clip, rect, &label, NORMAL * s, false, TEXT);
        }
    }
}

pub fn outline(target: &mut Target, clip: Rect, rect: Rect, colour: u32, thickness: i32) {
    fill(target, Rect { y1: rect.y0 + thickness, ..rect }.intersect(clip), colour);
    fill(target, Rect { y0: rect.y1 - thickness, ..rect }.intersect(clip), colour);
    fill(target, Rect { x1: rect.x0 + thickness, ..rect }.intersect(clip), colour);
    fill(target, Rect { x0: rect.x1 - thickness, ..rect }.intersect(clip), colour);
}

pub fn blit(target: &mut Target, clip: Rect, x: i32, y: i32, pixels: &IconPixels, scale: i32) {
    let clip = clip.intersect(target.bounds());
    for row in 0..ICON_SIZE as i32 {
        for column in 0..ICON_SIZE as i32 {
            let pixel = pixels[(row * ICON_SIZE as i32 + column) as usize];
            let alpha = pixel >> 24;
            if alpha == 0 {
                continue;
            }
            let block = Rect::new(x + column * scale, y + row * scale, scale, scale).intersect(clip);
            for py in block.y0..block.y1 {
                for px in block.x0..block.x1 {
                    let index = py as usize * target.width + px as usize;
                    target.pixels[index] = blend_linear(target.pixels[index], pixel, alpha);
                }
            }
        }
    }
}

/// refid: 162
fn disc(target: &mut Target, clip: Rect, centre_x: i32, centre_y: i32, radius: i32, colour: u32) {
    let clip = clip.intersect(target.bounds());
    let area = Rect { x0: centre_x - radius, y0: centre_y - radius, x1: centre_x + radius, y1: centre_y + radius }.intersect(clip);
    let limit = f64::from(radius * radius);
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let mut inside = 0;
            for sample_y in 0..4 {
                for sample_x in 0..4 {
                    let dx = f64::from(x - centre_x) + (f64::from(sample_x) + 0.5) / 4.0;
                    let dy = f64::from(y - centre_y) + (f64::from(sample_y) + 0.5) / 4.0;
                    if dx * dx + dy * dy <= limit {
                        inside += 1;
                    }
                }
            }
            let index = y as usize * target.width + x as usize;
            target.pixels[index] = blend_linear(target.pixels[index], colour, inside * 255 / 16);
        }
    }
}

/// refid: 163
fn text_box(target: &mut Target, clip: Rect, text: &mut Text, centre_x: i32, centre_y: i32, lines: &[(&str, bool, u32)], scale: i32) -> Rect {
    let advance = NORMAL * scale;
    let line_height = 18 * scale;
    let columns = lines.iter().map(|(line, _, _)| line.chars().count()).max().unwrap_or(0) as i32;
    let width = columns * advance + 24 * scale;
    let height = lines.len() as i32 * line_height + 16 * scale;
    let rect = Rect::new(centre_x - width / 2, centre_y - height / 2, width, height);
    fill(target, rect.intersect(clip), PANEL);
    outline(target, clip, rect, LINE, scale);
    for (index, (line, bold, colour)) in lines.iter().enumerate() {
        let row = Rect::new(rect.x0, rect.y0 + 8 * scale + index as i32 * line_height, width, line_height);
        text.draw_centred(target, clip, row, line, advance, *bold, *colour);
    }
    rect
}

fn columns_for(window_width: u32, scale: i32) -> usize {
    ((window_width as i32 - 64 * scale) / (NORMAL * scale)).max(8) as usize
}

/// refid: 164
pub fn draw_message(target: &mut Target, clip: Rect, text: &mut Text, name: &str, reason: &str, scale: i32) -> Rect {
    let columns = columns_for(target.width as u32, scale);
    let name = text::keep_end(name, columns);
    let reason: String = reason.chars().take(columns).collect();
    let (x, y) = (target.width as i32 / 2, target.height as i32 / 2);
    text_box(target, clip, text, x, y, &[(&name, true, TEXT), (&reason, false, TEXT)], scale)
}

/// refid: 355
fn notice_centre(window_height: u32, bar: Option<&TimeBar>, scale: i32) -> i32 {
    let low = window_height as i32 - 40 * scale;
    bar.map_or(low, |bar| low.min(bar.rect.y0 - (BAR_LABEL + BAR_LABEL_GAP + 4 + 17) * scale))
}

pub fn draw_notice(target: &mut Target, clip: Rect, text: &mut Text, notice: &str, bar: Option<&TimeBar>, scale: i32) -> Rect {
    let notice: String = notice.chars().take(columns_for(target.width as u32, scale)).collect();
    let (x, y) = (target.width as i32 / 2, notice_centre(target.height as u32, bar, scale));
    text_box(target, clip, text, x, y, &[(&notice, false, TEXT)], scale)
}

pub const SHORTCUTS: [(&str, &str); 22] = [
    ("Right Arrow, D, W", "Next File"),
    ("Left Arrow, A, S", "Previous File"),
    ("+, Wheel Up", "Zoom In"),
    ("-, Wheel Down", "Zoom Out"),
    ("Drag", "Move Image"),
    ("C", "Fit to Window"),
    ("R", "Rotate Right"),
    ("Shift+R", "Rotate Left"),
    ("Ctrl+S", "Save"),
    ("Delete", "Move to Trash"),
    ("F5", "Slideshow"),
    ("Space", "Pause, Continue"),
    (",", "Previous Frame"),
    (".", "Next Frame"),
    ("Shift+Left Arrow", "Back 5 Seconds"),
    ("Shift+Right Arrow", "Forward 5 Seconds"),
    ("Up Arrow", "Volume Up"),
    ("Down Arrow", "Volume Down"),
    ("M", "Mute"),
    ("F11", "Fullscreen"),
    ("H", "Keyboard Shortcuts"),
    ("Escape", "Quit"),
];
const HELP_TITLE: &str = "Keyboard Shortcuts";
const HELP_LINE: i32 = 18;
const HELP_GAP: i32 = 3;

fn help_columns() -> (i32, i32) {
    let longest = |texts: &mut dyn Iterator<Item = &str>| texts.map(|text| text.chars().count()).max().unwrap_or(0) as i32;
    (longest(&mut SHORTCUTS.iter().map(|row| row.0)), longest(&mut SHORTCUTS.iter().map(|row| row.1)))
}

pub fn help_rect(window_width: u32, window_height: u32, scale: i32) -> Rect {
    let (keys, actions) = help_columns();
    let width = ((keys + HELP_GAP + actions) * NORMAL + 2 * DIALOG_PAD) * scale;
    let height = (HEADING + SHORTCUTS.len() as i32 * HELP_LINE + DIALOG_PAD) * scale;
    Rect::new((window_width as i32 - width) / 2, (window_height as i32 - height) / 2, width, height)
}

pub fn draw_help(target: &mut Target, clip: Rect, text: &mut Text, scale: i32) -> Rect {
    let rect = help_rect(target.width as u32, target.height as u32, scale);
    fill(target, rect.intersect(clip), PANEL);
    outline(target, clip, rect, LINE, scale);
    let advance = NORMAL * scale;
    let left = rect.x0 + DIALOG_PAD * scale;
    let baseline = |top: i32, height: i32| top + (height * scale + text::cap_height(advance)) / 2;
    text.draw(target, clip, left, baseline(rect.y0 + 4 * scale, HEADING - 4), HELP_TITLE, advance, true, TEXT);
    let (keys, _) = help_columns();
    for (index, (key, action)) in SHORTCUTS.iter().enumerate() {
        let line = baseline(rect.y0 + (HEADING + index as i32 * HELP_LINE) * scale, HELP_LINE);
        text.draw(target, clip, left, line, key, advance, false, ACCENT);
        text.draw(target, clip, left + (keys + HELP_GAP) * advance, line, action, advance, false, TEXT);
    }
    rect
}

pub fn notice_area(window_width: u32, window_height: u32, bar: Option<&TimeBar>, scale: i32) -> Rect {
    Rect::new(0, notice_centre(window_height, bar, scale) - 24 * scale, window_width as i32, 48 * scale)
}

pub fn draw_tooltip(target: &mut Target, clip: Rect, text: &mut Text, tip: &str, pointer_x: i32, pointer_y: i32, scale: i32) -> Rect {
    let rect = tooltip_rect(tip, pointer_x, pointer_y, (target.width as i32, target.height as i32), scale);
    fill(target, rect.intersect(clip), PANEL);
    outline(target, clip, rect, LINE, scale);
    text.draw_centred(target, clip, rect, tip, NORMAL * scale, false, TEXT);
    rect
}

/// refid: 366
pub fn tooltip_rect(tip: &str, pointer_x: i32, pointer_y: i32, window: (i32, i32), scale: i32) -> Rect {
    let width = text::width(tip, NORMAL * scale) + 12 * scale;
    let height = 20 * scale;
    let x = (pointer_x - width / 2).min(window.0 - width - 2 * scale).max(2 * scale);
    let below = pointer_y + 20 * scale;
    let y = if below + height <= window.1 { below } else { pointer_y - 20 * scale - height };
    Rect::new(x, y, width, height)
}

/// refid: 165
pub struct Dialog {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

pub fn format_bytes(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

pub struct DialogLayout {
    pub rect: Rect,
    open: Rect,
    cancel: Rect,
    path: Vec<String>,
    scale: i32,
}

const DIALOG_WIDTH: i32 = 520;
const DIALOG_HEIGHT: i32 = 164;
const DIALOG_PAD: i32 = 16;
const DIALOG_NAMES: i32 = 12;
const DIALOG_LINE: i32 = 20;

/// refid: 166
pub fn wrap_path(path: &str, columns: usize) -> Vec<String> {
    let mut rest: Vec<char> = path.chars().collect();
    let mut lines = Vec::new();
    while rest.len() > columns {
        let cut = rest[..columns].iter().rposition(|character| *character == '/').filter(|at| *at > 0).map_or(columns, |at| at + 1);
        lines.push(rest.drain(..cut).collect());
    }
    lines.push(rest.into_iter().collect());
    lines
}

impl DialogLayout {
    pub fn new(dialog: &Dialog, window_width: u32, window_height: u32, scale: i32) -> DialogLayout {
        let width = (DIALOG_WIDTH * scale).min(window_width as i32 - 16 * scale).max(200 * scale);
        let columns = ((width / scale - 2 * DIALOG_PAD) / NORMAL - DIALOG_NAMES).max(4) as usize;
        let mut path = wrap_path(&dialog.path, columns);
        let most = ((window_height as i32 / scale - 16 - DIALOG_HEIGHT) / DIALOG_LINE + 1).max(1) as usize;
        if path.len() > most {
            path.drain(..path.len() - most);
            let kept: String = path[0].chars().skip(1).collect();
            path[0] = format!("\u{2026}{kept}");
        }
        let height = (DIALOG_HEIGHT + (path.len() as i32 - 1) * DIALOG_LINE) * scale;
        let rect = Rect::new((window_width as i32 - width) / 2, (window_height as i32 - height) / 2, width, height);
        let button = |right: i32| Rect::new(rect.x1 - right * scale, rect.y1 - 36 * scale, 72 * scale, 24 * scale);
        DialogLayout { rect, open: button(168), cancel: button(88), path, scale }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if self.open.contains(x, y) {
            Some(Hit::DialogOpen)
        } else if self.cancel.contains(x, y) {
            Some(Hit::DialogCancel)
        } else {
            self.rect.contains(x, y).then_some(Hit::Dialog)
        }
    }

    pub fn draw(&self, target: &mut Target, clip: Rect, text: &mut Text, dialog: &Dialog, hover: Option<Hit>, pressed: Option<Hit>) {
        let s = self.scale;
        let rect = self.rect;
        fill(target, rect.intersect(clip), PANEL);
        outline(target, clip, rect, LINE, s);
        let advance = NORMAL * s;
        let left = rect.x0 + DIALOG_PAD * s;
        let value_x = left + DIALOG_NAMES * advance;
        text.draw(target, clip, left, rect.y0 + 26 * s, "Large Image", advance, true, TEXT);
        let rows = [
            ("Dimensions", format!("{} \u{d7} {} px", dialog.width, dialog.height)),
            ("Memory", format_bytes(dialog.bytes)),
            ("Warning", "File may be manipulated".to_string()),
        ];
        let mut baseline = rect.y0 + 52 * s;
        text.draw(target, clip, left, baseline, "File", advance, false, TEXT_DIM);
        for line in &self.path {
            text.draw(target, clip, value_x, baseline, line, advance, false, TEXT);
            baseline += DIALOG_LINE * s;
        }
        for (name, value) in &rows {
            text.draw(target, clip, left, baseline, name, advance, false, TEXT_DIM);
            text.draw(target, clip, value_x, baseline, value, advance, false, TEXT);
            baseline += DIALOG_LINE * s;
        }
        for (button, caption, hit) in [(self.open, "Open", Hit::DialogOpen), (self.cancel, "Cancel", Hit::DialogCancel)] {
            let hovered = hover == Some(hit);
            let face = if hovered && pressed == Some(hit) { LINE } else if hovered { FACE_HOVER } else { FACE };
            fill(target, button.intersect(clip), face);
            outline(target, clip, button, LINE, s);
            text.draw_centred(target, clip, button, caption, advance, false, TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        Values {
            video: None,
            always_on_top: false,
            slideshow: false,
            shuffle: false,
            repeat: false,
            fullscreen: true,
            sort_by: SortBy::Name,
            adjust: Adjust::default(),
            interval_ms: 5000,
            background: Background::Black,
            panel_width: PANEL_WIDTH,
            title: Title::FileName,
            open_list: None,
            picker: None,
        }
    }

    #[test]
    fn interval_format() {
        assert_eq!(format_interval(5000), "00:00:05.000");
        assert_eq!(format_interval(3_723_004), "01:02:03.004");
        assert_eq!(format_interval(360_000_000), "100:00:00.000");
    }

    #[test]
    fn interval_slider_ends_and_steps() {
        assert_eq!(position_to_interval(0.0), 100);
        assert_eq!(position_to_interval(1.0), 600_000);
        assert_eq!(interval_to_position(100), 0.0);
        assert_eq!(interval_to_position(600_000), 1.0);
        assert_eq!(interval_to_position(7_200_000), 1.0);
        let mut last = 0;
        for step in 0..=1000 {
            let interval = position_to_interval(f64::from(step) / 1000.0);
            assert_eq!(interval % 100, 0);
            assert!(interval >= last);
            last = interval;
        }
        for interval in (100..=600_000).step_by(100) {
            let back = position_to_interval(interval_to_position(interval));
            assert_eq!(back, interval);
        }
    }

    #[test]
    fn adjust_slider_round_trip() {
        for value in -100..=100 {
            assert_eq!(position_to_adjust(adjust_to_position(value)), value);
        }
    }

    #[test]
    fn picker_round_trip_and_limits() {
        let mut picker = Picker::new(3_723_004);
        assert_eq!(picker.values, [1, 2, 3, 4]);
        assert_eq!(picker.interval_ms(), 3_723_004);
        picker.step(1, false);
        picker.step(1, false);
        picker.step(1, false);
        assert_eq!(picker.values[1], 59);
        picker.step(1, true);
        assert_eq!(picker.values[1], 0);
        picker.focus = Some(3);
        picker.fresh = true;
        for digit in [9, 9, 9, 7] {
            picker.type_digit(digit);
        }
        assert_eq!(picker.values[3], 7);
        picker.erase_digit();
        assert_eq!(picker.values[3], 0);
    }

    #[test]
    fn panel_sits_in_the_top_right_corner_and_grows_with_the_picker() {
        let layout = Layout::new(&values(), 1920, 1);
        assert_eq!(layout.panel.x1, 1920 - MARGIN);
        assert_eq!(layout.panel.y0, MARGIN);
        assert_eq!(layout.panel.width(), PANEL_WIDTH as i32);
        let mut with_picker = values();
        with_picker.picker = Some(Picker::new(5000));
        let taller = Layout::new(&with_picker, 1920, 1);
        assert!(taller.panel.height() > layout.panel.height());
    }

    fn video() -> VideoValues {
        VideoValues { playing: true, time: 12.4, duration: Some(90.0), volume: 80, mute: false }
    }

    #[test]
    fn the_video_section_comes_first_and_only_with_a_video() {
        let image = Layout::new(&values(), 1920, 1);
        assert!(image.widgets.iter().all(|widget| !matches!(widget.hit, Hit::Play | Hit::Pause | Hit::Mute | Hit::Slider(Slider::Position | Slider::Volume))));
        let mut shown = values();
        shown.video = Some(video());
        let layout = Layout::new(&shown, 1920, 1);
        let top = |hit: Hit| layout.widgets.iter().find(|widget| widget.hit == hit).map(|widget| widget.rect.y0).unwrap();
        assert!(top(Hit::Pause) < top(Hit::Slider(Slider::Volume)));
        assert!(layout.widgets.iter().all(|widget| widget.hit != Hit::Slider(Slider::Position)), "the position is on the time bar");
        assert_eq!(top(Hit::Slider(Slider::Volume)) + (BUTTON_ROW - BUTTON) / 2, top(Hit::Mute));
        assert!(top(Hit::Mute) < top(Hit::Toggle(Toggle::AlwaysOnTop)));
        let first = image.widgets.iter().find(|widget| widget.hit == Hit::Toggle(Toggle::AlwaysOnTop)).unwrap().rect.y0;
        assert_eq!(layout.panel.height() - image.panel.height(), top(Hit::Toggle(Toggle::AlwaysOnTop)) - first);
        shown.video = Some(VideoValues { playing: false, ..video() });
        let paused = Layout::new(&shown, 1920, 1);
        assert!(paused.widgets.iter().any(|widget| widget.hit == Hit::Play));
    }

    fn bar(video: &VideoValues, width: u32, height: u32, panel: Option<Rect>) -> TimeBar {
        TimeBar::new(video, width, height, panel, 1)
    }

    #[test]
    fn the_time_bar_spans_the_bottom_and_stops_left_of_a_low_panel() {
        let short = Rect::new(1588, 8, 324, 560);
        let wide = bar(&video(), 1920, 1080, Some(short));
        assert_eq!(wide.rect, Rect::new(8, 1042, 1904, 30));
        let tall = Rect::new(476, 8, 316, 580);
        let beside = bar(&video(), 800, 600, Some(tall));
        assert_eq!((beside.rect.x0, beside.rect.x1), (8, 468));
        assert!(beside.rect.x1 + MARGIN <= tall.x0);
        let tiny = bar(&video(), 40, 600, Some(Rect::new(0, 8, 40, 590)));
        assert!(tiny.rect.width() >= 0 && tiny.track.is_empty());
    }

    #[test]
    fn the_track_takes_clicks_between_the_times() {
        let shown = VideoValues { time: 30.0, duration: Some(120.0), ..video() };
        let wide = bar(&shown, 1920, 1080, None);
        let middle = f64::from(wide.rect.y0 + wide.rect.y1) / 2.0;
        let (from, to) = knob_range(wide.track, 1);
        assert_eq!(wide.hit(f64::from(from), middle), Some(Hit::Slider(Slider::Position)));
        assert_eq!(wide.hit(f64::from(wide.rect.x0 + 2), middle), Some(Hit::TimeBar));
        assert_eq!(wide.hit(f64::from(wide.rect.x0 + 15), middle), Some(Hit::BarPause));
        let paused = bar(&VideoValues { playing: false, ..shown.clone() }, 1920, 1080, None);
        assert_eq!(paused.hit(f64::from(paused.rect.x0 + 15), middle), Some(Hit::BarPlay));
        assert_eq!(Hit::BarPause.tooltip(), Some("Pause (Space)"));
        assert_eq!(wide.hit(f64::from(wide.rect.x1 - 2), middle), Some(Hit::TimeBar));
        assert_eq!(wide.hit(960.0, f64::from(wide.rect.y0 - 1)), None);
        assert_eq!(wide.time_at(f64::from(from)), Some(0.0));
        assert_eq!(wide.time_at(f64::from(to)), Some(120.0));
        assert_eq!(wide.time_at(0.0), Some(0.0));
        assert_eq!(wide.time_at(5000.0), Some(120.0));
        let half = wide.time_at(f64::from(from + to) / 2.0).unwrap();
        assert!((half - 60.0).abs() < 0.1, "{half}");
        let text_end = wide.button.x1 + TIME_GAP + text::width("0:30", NORMAL);
        assert!(text_end + TIME_GAP <= wide.track.x0);
        assert!(wide.track.x1 + TIME_GAP + text::width("2:00", NORMAL) <= wide.rect.x1 - BAR_PAD);
        let unknown = bar(&VideoValues { duration: None, ..video() }, 1920, 1080, None);
        assert_eq!(unknown.hit(960.0, middle), Some(Hit::TimeBar));
        assert_eq!(unknown.time_at(960.0), None);
    }

    #[test]
    fn long_times_keep_the_track_apart_from_the_texts() {
        let shown = VideoValues { time: 754.0, duration: Some(40000.0), ..video() };
        let wide = bar(&shown, 1280, 720, None);
        assert_eq!((wide.time.as_str(), wide.length.as_str()), ("0:12:34", "11:06:40"));
        let longest = text::width(&wide.length, NORMAL);
        assert!(wide.button.x1 + TIME_GAP + longest + TIME_GAP <= wide.track.x0);
        assert!(wide.track.x1 + TIME_GAP + longest <= wide.rect.x1 - BAR_PAD);
    }

    #[test]
    fn a_narrow_time_bar_draws_nothing_outside_itself() {
        for width in [40, 60, 90, 120, 200] {
            let (window_width, window_height) = (width + 16, 120);
            let shown = bar(&video(), window_width, window_height, None);
            let mut pixels = vec![0u32; (window_width * window_height) as usize];
            let mut target = Target { pixels: &mut pixels, width: window_width as usize, height: window_height as usize };
            let bounds = target.bounds();
            shown.draw(&mut target, bounds, &mut Text::default(), None, Some(Hit::BarPause), None);
            for (index, pixel) in pixels.iter().enumerate() {
                let (x, y) = ((index % window_width as usize) as f64, (index / window_width as usize) as f64);
                assert!(*pixel == 0 || shown.rect.contains(x, y), "window {window_width}: pixel at {x}, {y} outside the bar {:?}", shown.rect);
            }
        }
    }

    #[test]
    fn a_tooltip_at_the_bottom_edge_shows_above_the_pointer() {
        let low = tooltip_rect("Pause (Space)", 30, 1057, (1920, 1080), 1);
        assert!(low.y1 <= 1057 && low.y0 >= 0, "{low:?}");
        let high = tooltip_rect("Pause (Space)", 30, 100, (1920, 1080), 1);
        assert_eq!(high.y0, 120);
    }

    #[test]
    fn a_notice_stays_above_the_time_bar_and_its_label() {
        let shown = bar(&video(), 1920, 1080, None);
        let box_bottom = notice_centre(1080, Some(&shown), 1) + 17;
        assert!(box_bottom <= shown.area(1920).y0 - 4, "{box_bottom}");
        assert_eq!(notice_centre(1080, None, 1), 1040);
        assert!(notice_area(1920, 1080, Some(&shown), 1).y0 < notice_area(1920, 1080, None, 1).y0);
    }

    #[test]
    fn the_time_fits_beside_the_button() {
        for (time, duration) in [(12.0, Some(90.0)), (754.0, Some(2700.0)), (5000.0, Some(7300.0)), (12.0, None), (40000.0, Some(400000.0))] {
            let mut shown = values();
            shown.video = Some(VideoValues { time, duration, ..video() });
            for width in [PANEL_WIDTH, 300] {
                shown.panel_width = width;
                let layout = Layout::new(&shown, 1920, 1);
                let found = layout.labels.iter().find_map(|label| match label {
                    Label::Text { text, x, size, .. } => Some((text.clone(), *x, *size)),
                    _ => None,
                });
                let (text, x, size) = found.expect("no time");
                assert!(x + text::width(&text, size) <= layout.panel.x1 - PAD_RIGHT, "{text} at width {width}");
            }
        }
        assert_eq!(playback_time(12.4, Some(90.0)), ("0:12".to_string(), "1:30".to_string()));
        assert_eq!(playback_time(12.4, Some(3600.0)), ("0:00:12".to_string(), "1:00:00".to_string()));
        assert_eq!(playback_time(75.0, None), ("1:15".to_string(), String::new()));
        assert_eq!(format_time(3725.0, false), "1:02:05");
        assert_eq!(format_time(-3.0, false), "0:00");
        assert_eq!(format_time(f64::NAN, false), "0:00");
    }

    #[test]
    fn every_control_is_inside_the_panel_and_can_be_hit() {
        let mut shown = values();
        shown.picker = Some(Picker::new(5000));
        shown.video = Some(video());
        for width in [PANEL_WIDTH, 300, 480] {
            shown.panel_width = width;
            for scale in [1, 2] {
                let layout = Layout::new(&shown, 1920, scale);
                for widget in &layout.widgets {
                    let rect = widget.rect;
                    assert_eq!(rect.intersect(layout.panel), rect, "{:?} at width {width}", widget.hit);
                    if !matches!(widget.kind, Kind::Frame) {
                        let (x, y) = (f64::from(rect.x0 + rect.x1) / 2.0, f64::from(rect.y0 + rect.y1) / 2.0);
                        assert_eq!(layout.hit(x, y), Some(widget.hit));
                    }
                }
            }
        }
    }

    #[test]
    fn the_name_and_the_version_open_the_panel() {
        assert!(!crate::VERSION.is_empty());
        let mut shown = values();
        for (width, scale, with_video) in [(PANEL_WIDTH, 1, false), (PANEL_WIDTH, 2, true), (480, 1, true)] {
            shown.panel_width = width;
            shown.video = with_video.then(video);
            let layout = Layout::new(&shown, 1920, scale);
            let texts: Vec<(&str, i32, i32, i32)> = layout
                .labels
                .iter()
                .filter_map(|label| match label {
                    Label::Text { text, x, baseline, size, .. } => Some((text.as_str(), *x, *baseline, *size)),
                    _ => None,
                })
                .collect();
            let [(name, name_x, name_baseline, size), (version, version_x, version_baseline, _), ..] = texts[..] else {
                panic!("no name and version in {texts:?}");
            };
            assert_eq!((name, version), (NAME, crate::VERSION));
            assert_eq!(name_baseline, version_baseline);
            assert!(name_x + text::width(name, size * scale) < version_x, "width {width}, scale {scale}");
            assert!(version_x + text::width(version, size * scale) <= layout.panel.x1 - PAD_RIGHT * scale, "width {width}, scale {scale}");
            let highest = layout.widgets.iter().map(|widget| widget.rect.y0).min().unwrap();
            let first_heading = layout.labels.iter().find_map(|label| match label {
                Label::Heading { baseline, .. } => Some(*baseline),
                _ => None,
            });
            assert!(name_baseline - text::cap_height(size * scale) > layout.panel.y0, "width {width}, scale {scale}");
            assert!(name_baseline < highest && Some(name_baseline) < first_heading, "width {width}, scale {scale}");
        }
    }

    #[test]
    fn widgets_do_not_overlap() {
        let mut shown = values();
        shown.picker = Some(Picker::new(5000));
        shown.video = Some(video());
        let layout = Layout::new(&shown, 1920, 1);
        let solid: Vec<&Widget> = layout.widgets.iter().filter(|widget| !matches!(widget.kind, Kind::Frame)).collect();
        for (index, a) in solid.iter().enumerate() {
            for b in &solid[index + 1..] {
                assert!(a.rect.intersect(b.rect).is_empty(), "{:?} overlaps {:?}", a.hit, b.hit);
            }
        }
    }

    #[test]
    fn row_names_fit_before_the_controls() {
        for name in ["Playback", "Position", "Volume", "Options", "Actions", "Sort By", "Window Title", "Brightness", "Contrast", "Effects", "Interval", "Transparency"] {
            assert!(NAME_X + text::width(name, NORMAL) <= CONTROL_X - 2, "{name}");
        }
    }

    #[test]
    fn the_shortcut_page_fits_the_first_window_and_names_each_key_once() {
        let rect = help_rect(800, 600, 1);
        assert!(rect.x0 >= 0 && rect.y0 >= 0 && rect.x1 <= 800 && rect.y1 <= 600, "{rect:?}");
        let mut keys: Vec<&str> = SHORTCUTS.iter().flat_map(|(keys, _)| keys.split(", ")).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    #[test]
    fn edge_drag_changes_the_width_within_limits() {
        let layout = Layout::new(&values(), 1000, 1);
        assert_eq!(layout.width_for_edge(f64::from(layout.panel.x1 - 300), 1000), 300);
        assert_eq!(layout.width_for_edge(f64::from(layout.panel.x1 - 10), 1000), PANEL_WIDTH);
        assert_eq!(layout.width_for_edge(-500.0, 1000), 1000 - 2 * MARGIN as u32);
    }

    #[test]
    fn dialog_buttons() {
        let dialog = Dialog { path: "/pictures/large.png".into(), width: 20000, height: 16000, bytes: 1_280_000_000 };
        let layout = DialogLayout::new(&dialog, 1280, 720, 1);
        let centre = |rect: Rect| (f64::from(rect.x0 + rect.x1) / 2.0, f64::from(rect.y0 + rect.y1) / 2.0);
        let (x, y) = centre(layout.open);
        assert_eq!(layout.hit(x, y), Some(Hit::DialogOpen));
        let (x, y) = centre(layout.cancel);
        assert_eq!(layout.hit(x, y), Some(Hit::DialogCancel));
        assert_eq!(layout.hit(1.0, 1.0), None);
        assert_eq!(format_bytes(1_280_000_000), "1.28 GB");
    }

    #[test]
    fn long_paths_wrap_after_a_slash_and_keep_every_character() {
        let path = "/home/user/pictures/holiday 2024/a very long folder name/image.png";
        let lines = wrap_path(path, 24);
        assert!(lines.iter().all(|line| line.chars().count() <= 24), "{lines:?}");
        assert_eq!(lines.concat(), path);
        assert_eq!(lines[0], "/home/user/pictures/");
        assert_eq!(wrap_path("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(wrap_path("/a.png", 20), ["/a.png"]);
        let dialog = Dialog { path: path.repeat(40), width: 1, height: 1, bytes: 1 };
        let layout = DialogLayout::new(&dialog, 1280, 720, 1);
        assert!(layout.rect.y0 >= 0 && layout.rect.y1 <= 720);
        assert!(layout.path[0].starts_with('\u{2026}'));
    }
}
