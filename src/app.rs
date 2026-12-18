use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::x11::WindowAttributesExtX11;
use winit::window::{CursorIcon, Fullscreen, Window, WindowId, WindowLevel};

use crate::config::{Config, INTERVAL_MIN_MS};
use crate::frame::Frame;
use crate::loader::{self, Entry, SortBy};
use crate::orient::Orient;
use crate::playback::{Playback, Shown};
use crate::render::{self, Picture, Rect, Scene, Target, Tone, View};
use crate::save::{self, SaveRequest, Saved};
use crate::startup::Gate;
use crate::text::Text;
use crate::timing::Timing;
use crate::tone::Adjust;
use crate::trash;
use crate::ui::{self, Action, Dialog, DialogLayout, Hit, Layout, List, Picker, Slider, TimeBar, Toggle, Values, VideoValues};
use crate::video;

/// refid: 1
const MEMORY_LIMIT: u64 = 1_000_000_000;
/// refid: 2
const NEIGHBOUR_BUDGET: u64 = 256_000_000;
/// refid: 3
const ZOOM_STEP: f64 = 1.259_921_049_894_873_2;
/// refid: 4
const WINDOW_SIZE: (u32, u32) = (800, 600);
/// refid: 5
const PANEL_REST: Duration = Duration::from_secs(2);
const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
const NOTICE_TIME: Duration = Duration::from_secs(3);
const WHEEL_PIXELS_PER_STEP: f64 = 15.0;
const SEEK_STEP: f64 = 5.0;
const VOLUME_STEP: i64 = 5;
/// refid: 289
const FIRST_FRAME_WAIT: Duration = Duration::from_secs(10);

pub enum Message {
    Frame { job: u64, orient: Orient, frame: Frame },
    Done { job: u64 },
    Failed { job: u64, reason: String },
    TooLarge { job: u64, width: u32, height: u32, bytes: u64 },
    Folder { folder: PathBuf, entries: Vec<Entry> },
    Saved { path: PathBuf, result: Result<Saved, String> },
    Trashed { path: PathBuf, result: Result<(), String> },
}

#[derive(Clone)]
pub struct Outbox {
    pub sender: Sender<Message>,
    pub waker: Arc<OnceLock<EventLoopProxy<()>>>,
}

impl Outbox {
    fn send(&self, message: Message) {
        if self.sender.send(message).is_ok() {
            if let Some(waker) = self.waker.get() {
                let _ = waker.send_event(());
            }
        }
    }
}

struct Job {
    id: u64,
    path: PathBuf,
    limit: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn run_job(id: u64, path: PathBuf, limit: u64, cancel: Arc<AtomicBool>, outbox: Outbox) {
    let probe = match loader::probe(&path) {
        Ok(probe) => probe,
        Err(reason) => return outbox.send(Message::Failed { job: id, reason }),
    };
    let too_large = |bytes| Message::TooLarge { job: id, width: probe.width, height: probe.height, bytes };
    if probe.decoded_bytes() > limit {
        return outbox.send(too_large(probe.decoded_bytes()));
    }
    let mut total = 0u64;
    let mut over_limit = false;
    let result = loader::decode(&path, &mut |orient, frame| {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        total += frame.bytes() as u64;
        if total > limit {
            over_limit = true;
            return false;
        }
        outbox.send(Message::Frame { job: id, orient, frame });
        true
    });
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    outbox.send(match result {
        _ if over_limit => too_large(total),
        Ok(()) => Message::Done { job: id },
        Err(reason) => Message::Failed { job: id, reason },
    });
}

struct Image {
    path: PathBuf,
    frames: Vec<Frame>,
    video: Option<Playback>,
    file_orient: Orient,
    orient: Orient,
    adjust: Adjust,
    tone: Tone,
    current: usize,
    loading: bool,
    playing: bool,
    next_frame_at: Option<Instant>,
    played_once: bool,
}

impl Image {
    fn new(path: PathBuf, orient: Orient, frame: Frame) -> Image {
        Image {
            path,
            frames: vec![frame],
            video: None,
            file_orient: orient,
            orient,
            adjust: Adjust::default(),
            tone: Tone::new(Adjust::default()),
            current: 0,
            loading: true,
            playing: true,
            next_frame_at: None,
            played_once: false,
        }
    }

    fn from_video(path: PathBuf, video: Playback) -> Image {
        let orient = video_orient(video.rotation());
        Image {
            path,
            frames: Vec::new(),
            video: Some(video),
            file_orient: orient,
            orient,
            adjust: Adjust::default(),
            tone: Tone::new(Adjust::default()),
            current: 0,
            loading: false,
            playing: true,
            next_frame_at: None,
            played_once: false,
        }
    }

    /// refid: 290
    fn size(&self) -> (u32, u32) {
        match &self.video {
            Some(video) => video.size().unwrap_or((1, 1)),
            None => (self.frames[self.current].width, self.frames[self.current].height),
        }
    }

    fn shown_size(&self) -> (u32, u32) {
        let (width, height) = self.size();
        self.orient.shown_size(width, height)
    }

    fn animated(&self) -> bool {
        self.frames.len() > 1
    }

    fn bytes(&self) -> u64 {
        self.frames.iter().map(|frame| frame.bytes() as u64).sum()
    }

    fn reset_view(&mut self) {
        self.orient = self.file_orient;
        self.set_adjust(Adjust::default());
        self.current = 0;
        self.playing = true;
        self.next_frame_at = None;
        self.played_once = false;
    }

    fn set_adjust(&mut self, adjust: Adjust) {
        self.adjust = adjust;
        self.tone = Tone::new(adjust);
    }
}

enum Content {
    Empty,
    Image(Image),
    Failed { path: PathBuf, name: String, reason: String },
}

struct Preload {
    job: Job,
    image: Option<Image>,
    done: bool,
    failed: bool,
}

/// refid: 291
struct Starting {
    path: PathBuf,
    playback: Playback,
    since: Instant,
    /// refid: 326
    view: Option<View>,
}

/// refid: 327
struct Resume {
    path: PathBuf,
    time: f64,
    paused: bool,
    view: View,
}

struct Slideshow {
    order: Vec<PathBuf>,
    position: usize,
    shown_at: Instant,
    paused_after: Option<Duration>,
}

/// refid: 356
struct Scrub {
    path: PathBuf,
    resume: bool,
    target: Option<f64>,
    waiting: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Image,
    Slider(Slider),
    PanelEdge,
    Widget(Hit),
}

struct Graphics {
    window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    size: (u32, u32),
    scale: i32,
}

pub struct App {
    config: Config,
    stored_config: Config,
    outbox: Outbox,
    inbox: Receiver<Message>,
    graphics: Option<Graphics>,
    gate: Option<Gate>,
    text: Text,
    timing: Timing,

    content: Content,
    view: View,
    zoomed: bool,
    job: Option<Job>,
    next_job: u64,
    pending_path: Option<PathBuf>,
    starting: Option<Starting>,
    preload: Option<Preload>,
    kept: Option<Image>,
    direction: isize,
    settle: bool,
    entries: Vec<Entry>,
    folder: Option<PathBuf>,
    listing: bool,
    trashing: bool,
    trashed: Vec<PathBuf>,
    resume: Option<Resume>,
    slideshow: Option<Slideshow>,
    report_image: bool,

    pointer: Option<(f64, f64)>,
    modifiers: ModifiersState,
    drag: Drag,
    panel_visible: bool,
    panel_until: Option<Instant>,
    open_list: Option<List>,
    picker: Option<Picker>,
    hover: Option<Hit>,
    tooltip: Option<(&'static str, i32, i32)>,
    tooltip_due: Option<Instant>,
    dialog: Option<(Dialog, PathBuf)>,
    help: bool,
    notice: Option<(String, Instant)>,
    scrub: Option<Scrub>,
    video_frame_new: bool,

    redraw_all: bool,
    redraw_overlays: bool,
    overlays_drawn: Rect,
    fonts_warmed: bool,
}

impl App {
    pub fn new(config: Config, outbox: Outbox, inbox: Receiver<Message>, timing: bool) -> App {
        App {
            stored_config: config.clone(),
            config,
            outbox,
            inbox,
            graphics: None,
            gate: None,
            text: Text::default(),
            timing: Timing::new(timing),
            content: Content::Empty,
            view: View { scale: 1.0, x: 0.0, y: 0.0 },
            zoomed: false,
            job: None,
            next_job: 1,
            pending_path: None,
            starting: None,
            preload: None,
            kept: None,
            direction: 1,
            settle: false,
            entries: Vec::new(),
            folder: None,
            listing: false,
            trashing: false,
            trashed: Vec::new(),
            resume: None,
            slideshow: None,
            report_image: false,
            pointer: None,
            modifiers: ModifiersState::empty(),
            drag: Drag::None,
            panel_visible: false,
            panel_until: None,
            open_list: None,
            picker: None,
            hover: None,
            tooltip: None,
            tooltip_due: None,
            dialog: None,
            help: false,
            notice: None,
            scrub: None,
            video_frame_new: false,
            redraw_all: true,
            redraw_overlays: false,
            overlays_drawn: Rect::default(),
            fonts_warmed: false,
        }
    }

    fn start_job(&mut self, path: &Path, limit: u64) -> Job {
        let id = self.next_job;
        self.next_job += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let (thread_path, thread_cancel, outbox) = (path.to_path_buf(), cancel.clone(), self.outbox.clone());
        std::thread::spawn(move || run_job(id, thread_path, limit, thread_cancel, outbox));
        Job { id, path: path.to_path_buf(), limit, cancel }
    }

    /// refid: 6
    pub fn open(&mut self, path: &Path, approved: bool) {
        self.dialog = None;
        self.starting = None;
        if loader::is_video(path) {
            return self.start_video(path);
        }
        if let Some(kept) = self.kept.take_if(|kept| kept.path == path) {
            self.job = None;
            self.pending_path = None;
            self.install(kept);
            return;
        }
        if let Some(preload) = self.preload.take_if(|preload| preload.job.path == path) {
            if let Some(image) = preload.image {
                self.job = (!preload.done).then_some(preload.job);
                self.pending_path = None;
                let mut image = image;
                image.loading = !preload.done;
                self.install(image);
                return;
            }
            if !preload.failed {
                self.pending_path = Some(path.to_path_buf());
                self.job = Some(preload.job);
                return;
            }
        }
        self.preload = None;
        self.pending_path = Some(path.to_path_buf());
        self.job = Some(self.start_job(path, if approved { u64::MAX } else { MEMORY_LIMIT }));
    }

    fn start_video(&mut self, path: &Path) {
        self.job = None;
        self.preload = None;
        let waker = self.outbox.waker.clone();
        let wake = Box::new(move || {
            if let Some(waker) = waker.get() {
                let _ = waker.send_event(());
            }
        });
        let resume = self.resume.take().filter(|resume| resume.path == path);
        let slideshow_paused = self.slideshow.as_ref().is_some_and(|slideshow| slideshow.paused_after.is_some());
        let started = Playback::start(path, &self.config.sound, wake).and_then(|mut playback| {
            match &resume {
                Some(resume) => playback.resume(resume.time, resume.paused || slideshow_paused)?,
                None if slideshow_paused => playback.pause()?,
                None => {}
            }
            Ok(playback)
        });
        match started {
            Ok(playback) => {
                self.pending_path = Some(path.to_path_buf());
                let view = resume.map(|resume| resume.view);
                self.starting = Some(Starting { path: path.to_path_buf(), playback, since: Instant::now(), view });
            }
            Err(error) => {
                self.pending_path = None;
                self.show_failure(path.to_path_buf(), error.to_string());
            }
        }
    }

    /// refid: 292
    fn show_failure(&mut self, path: PathBuf, reason: String) {
        let name = path.file_name().map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy()).into_owned();
        self.content = Content::Failed { path: path.clone(), name, reason };
        self.set_title();
        if self.folder.as_deref() != path.parent() {
            self.list_folder(&path);
        }
        if let Some(slideshow) = &mut self.slideshow {
            slideshow.shown_at = Instant::now();
        }
        self.preload_next();
        self.redraw_all = true;
    }

    fn window_size(&self) -> (u32, u32) {
        self.graphics.as_ref().map_or((0, 0), |graphics| graphics.size)
    }

    fn scale(&self) -> i32 {
        self.graphics.as_ref().map_or(1, |graphics| graphics.scale)
    }

    fn image(&self) -> Option<&Image> {
        match &self.content {
            Content::Image(image) => Some(image),
            _ => None,
        }
    }

    fn image_mut(&mut self) -> Option<&mut Image> {
        match &mut self.content {
            Content::Image(image) => Some(image),
            _ => None,
        }
    }

    fn video(&self) -> Option<&Playback> {
        self.image().and_then(|image| image.video.as_ref())
    }

    fn video_mut(&mut self) -> Option<&mut Playback> {
        self.image_mut().and_then(|image| image.video.as_mut())
    }

    /// refid: 293
    fn video_command(&mut self, command: impl FnOnce(&mut Playback) -> Result<(), video::Error>) -> bool {
        let Some(video) = self.video_mut() else { return false };
        if let Err(error) = command(video) {
            self.notify(error.to_string());
        }
        self.redraw_overlays = true;
        true
    }

    fn install(&mut self, image: Image) {
        let path = image.path.clone();
        if let Content::Image(mut left) = std::mem::replace(&mut self.content, Content::Image(image)) {
            self.kept = None;
            if !left.loading && left.video.is_none() && left.path != path && left.bytes() <= NEIGHBOUR_BUDGET {
                left.reset_view();
                self.kept = Some(left);
            }
        }
        self.trim_neighbours();
        self.place_image();
        self.report_image = true;
        self.redraw_all = true;
        self.set_title();
        if let Some(slideshow) = &mut self.slideshow {
            slideshow.shown_at = Instant::now();
            if let Some(position) = slideshow.order.iter().position(|entry| *entry == path) {
                slideshow.position = position;
            }
        }
        self.settle = true;
    }

    /// refid: 7
    fn settle(&mut self) {
        self.settle = false;
        if let Some(path) = self.current_path() {
            if self.folder.as_deref() != path.parent() {
                self.list_folder(&path);
            }
        }
        self.preload_next();
    }

    fn trim_neighbours(&mut self) {
        let ahead = self.preload.as_ref().and_then(|preload| preload.image.as_ref()).map_or(0, Image::bytes);
        if self.kept.as_ref().is_some_and(|kept| kept.bytes() + ahead > NEIGHBOUR_BUDGET) {
            self.kept = None;
        }
    }

    fn browse_next(&self) -> Option<PathBuf> {
        let current = self.current_path()?;
        let position = self.entries.iter().position(|entry| entry.path == current)?;
        let next = (position as isize + self.direction).rem_euclid(self.entries.len() as isize) as usize;
        Some(self.entries[next].path.clone())
    }

    fn set_title(&self) {
        let Some(graphics) = &self.graphics else { return };
        let file = match &self.content {
            Content::Image(image) => Some(image.path.as_path()),
            Content::Failed { path, .. } => Some(path.as_path()),
            Content::Empty => None,
        };
        graphics.window.set_title(&self.config.window.title.text(file));
    }

    fn place_image(&mut self) {
        let (window_w, window_h) = self.window_size();
        let Some(image) = self.image() else { return };
        let (width, height) = image.shown_size();
        self.view = if self.zoomed {
            View::centered(width, height, window_w, window_h, self.view.scale)
        } else {
            View::fit(width, height, window_w, window_h)
        };
    }

    fn list_folder(&mut self, path: &Path) {
        let Some(folder) = path.parent().map(Path::to_path_buf) else { return };
        self.folder = Some(folder.clone());
        self.entries.clear();
        self.listing = true;
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let entries = loader::list_folder(&folder);
            outbox.send(Message::Folder { folder, entries });
        });
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.pending_path.clone().or_else(|| self.image().map(|image| image.path.clone()))
    }

    fn ensure_entries(&mut self) {
        if !self.entries.is_empty() {
            return;
        }
        if let Some(folder) = self.folder.clone().or_else(|| self.current_path().and_then(|path| path.parent().map(Path::to_path_buf))) {
            self.entries = loader::list_folder(&folder);
            loader::sort_entries(&mut self.entries, self.config.sort_by);
            self.folder = Some(folder);
        }
    }

    fn neighbour(&mut self, offset: isize) -> Option<PathBuf> {
        let current = self.current_path()?;
        let step = |position: usize, len: usize| (position as isize + offset).rem_euclid(len as isize) as usize;
        if let Some(slideshow) = &self.slideshow {
            let position = slideshow.order.iter().position(|path| *path == current).unwrap_or(slideshow.position);
            return slideshow.order.get(step(position, slideshow.order.len().max(1))).cloned();
        }
        self.ensure_entries();
        if self.entries.is_empty() {
            return None;
        }
        let position = self.entries.iter().position(|entry| entry.path == current);
        let target = match position {
            Some(position) => step(position, self.entries.len()),
            None if offset > 0 => 0,
            None => self.entries.len() - 1,
        };
        Some(self.entries[target].path.clone())
    }

    fn switch(&mut self, offset: isize) {
        self.direction = offset.signum();
        if let Some(path) = self.neighbour(offset) {
            if Some(&path) != self.current_path().as_ref() {
                self.open(&path, false);
            }
            if let Some(slideshow) = &mut self.slideshow {
                slideshow.shown_at = Instant::now();
            }
        }
    }

    fn slideshow_order(&mut self) -> Vec<PathBuf> {
        self.ensure_entries();
        let mut order: Vec<PathBuf> = self.entries.iter().map(|entry| entry.path.clone()).collect();
        if self.config.slideshow.shuffle {
            fastrand::shuffle(&mut order);
            if let Some(current) = self.current_path() {
                if let Some(position) = order.iter().position(|path| *path == current) {
                    order.swap(0, position);
                }
            }
        }
        order
    }

    fn rebuild_slideshow_order(&mut self) {
        if self.slideshow.is_none() {
            return;
        }
        let order = self.slideshow_order();
        let current = self.current_path();
        if let Some(slideshow) = &mut self.slideshow {
            slideshow.position = current.and_then(|current| order.iter().position(|path| *path == current)).unwrap_or(0);
            slideshow.order = order;
        }
        self.preload = None;
        self.preload_next();
    }

    fn set_slideshow(&mut self, on: bool) {
        if on == self.slideshow.is_some() {
            return;
        }
        self.preload = None;
        if on {
            let order = self.slideshow_order();
            if order.is_empty() {
                return;
            }
            let current = self.current_path();
            let position = current.and_then(|current| order.iter().position(|path| *path == current)).unwrap_or(0);
            self.slideshow = Some(Slideshow { order, position, shown_at: Instant::now(), paused_after: None });
            if let Some(image) = self.image_mut() {
                image.playing = true;
            }
            if self.video().is_some_and(|video| !video.playing() && !video.ended()) {
                self.video_command(Playback::play);
            }
            self.preload_next();
        } else {
            self.slideshow = None;
        }
        self.redraw_overlays = true;
    }

    fn slideshow_next(&self) -> Option<PathBuf> {
        let slideshow = self.slideshow.as_ref()?;
        let next = slideshow.position + 1;
        if next < slideshow.order.len() {
            Some(slideshow.order[next].clone())
        } else if self.config.slideshow.repeat && !self.config.slideshow.shuffle {
            slideshow.order.first().cloned()
        } else {
            None
        }
    }

    fn preload_next(&mut self) {
        let (next, limit) = if self.slideshow.is_some() { (self.slideshow_next(), MEMORY_LIMIT) } else { (self.browse_next(), NEIGHBOUR_BUDGET) };
        let Some(next) = next else { return };
        if loader::is_video(&next) {
            return;
        }
        if self.current_path().as_ref() == Some(&next)
            || self.preload.as_ref().is_some_and(|preload| preload.job.path == next)
            || self.kept.as_ref().is_some_and(|kept| kept.path == next)
        {
            return;
        }
        let job = self.start_job(&next, limit);
        self.preload = Some(Preload { job, image: None, done: false, failed: false });
    }

    fn advance_slideshow(&mut self) {
        let Some(slideshow) = &self.slideshow else { return };
        let at_end = slideshow.position + 1 >= slideshow.order.len();
        if at_end && !self.config.slideshow.repeat {
            self.set_slideshow(false);
            return;
        }
        if at_end && self.config.slideshow.shuffle {
            let order = self.slideshow_order();
            if let Some(slideshow) = &mut self.slideshow {
                let last = slideshow.order.last().cloned();
                slideshow.order = order;
                if slideshow.order.len() > 1 && slideshow.order.first() == last.as_ref() {
                    slideshow.order.swap(0, 1);
                }
                slideshow.position = slideshow.order.len() - 1;
            }
        }
        let Some(slideshow) = &mut self.slideshow else { return };
        let next = (slideshow.position + 1) % slideshow.order.len();
        let path = slideshow.order[next].clone();
        slideshow.position = next;
        slideshow.shown_at = Instant::now();
        if Some(&path) != self.current_path().as_ref() {
            self.open(&path, false);
        } else if self.video().is_some_and(Playback::ended) {
            // refid: 328
            self.video_command(Playback::play);
        }
    }

    fn interval(&self) -> Duration {
        Duration::from_millis(self.config.slideshow.interval_ms)
    }

    fn store_config(&mut self) {
        if self.config != self.stored_config {
            if let Err(reason) = self.config.store() {
                self.notify(format!("Settings not saved: {reason}"));
            }
            self.stored_config = self.config.clone();
        }
    }

    fn notify(&mut self, notice: String) {
        self.notice = Some((notice, Instant::now() + NOTICE_TIME));
        self.redraw_overlays = true;
    }

    fn video_values(&self) -> Option<VideoValues> {
        let video = self.video()?;
        Some(VideoValues {
            playing: match self.scrub.as_ref().filter(|scrub| Some(scrub.path.as_path()) == self.video_path()) {
                Some(scrub) => scrub.resume,
                None => video.playing() && self.slideshow.as_ref().is_none_or(|slideshow| slideshow.paused_after.is_none()),
            },
            time: self.scrub.as_ref().filter(|scrub| Some(scrub.path.as_path()) == self.video_path()).and_then(|scrub| scrub.target).unwrap_or_else(|| video.shown_time()),
            duration: video.duration(),
            volume: self.config.sound.volume,
            mute: self.config.sound.mute,
        })
    }

    fn values(&self) -> Values {
        Values {
            video: self.video_values(),
            always_on_top: self.config.window.always_on_top,
            slideshow: self.slideshow.is_some(),
            shuffle: self.config.slideshow.shuffle,
            repeat: self.config.slideshow.repeat,
            fullscreen: self.config.window.fullscreen,
            sort_by: self.config.sort_by,
            adjust: self.image().map_or(Adjust::default(), |image| image.adjust),
            interval_ms: self.config.slideshow.interval_ms,
            background: self.config.window.background,
            panel_width: self.config.window.panel_width,
            title: self.config.window.title,
            open_list: self.open_list,
            picker: self.picker.clone(),
        }
    }

    fn layout(&self) -> Layout {
        Layout::new(&self.values(), self.window_size().0, self.scale())
    }

    fn time_bar(&self, layout: &Layout, values: &Values) -> Option<TimeBar> {
        let video = values.video.as_ref().filter(|_| self.panel_visible)?;
        let (width, height) = self.window_size();
        Some(TimeBar::new(video, width, height, Some(layout.panel), self.scale()))
    }

    fn hit_at(&self, x: f64, y: f64) -> Option<Hit> {
        if let Some((dialog, _)) = &self.dialog {
            let (width, height) = self.window_size();
            return DialogLayout::new(dialog, width, height, self.scale()).hit(x, y);
        }
        if !self.panel_visible {
            return None;
        }
        let values = self.values();
        let layout = Layout::new(&values, self.window_size().0, self.scale());
        layout.hit(x, y).or_else(|| self.time_bar(&layout, &values)?.hit(x, y))
    }

    fn set_fullscreen(&mut self, on: bool) {
        self.config.window.fullscreen = on;
        self.gate = None;
        if on {
            self.apply_window_level();
        }
        if let Some(graphics) = &self.graphics {
            graphics.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            if !on {
                let state = &self.config.window;
                let size = PhysicalSize::new(state.width.unwrap_or(WINDOW_SIZE.0), state.height.unwrap_or(WINDOW_SIZE.1));
                let _ = graphics.window.request_inner_size(size);
                if let (Some(x), Some(y)) = (state.x, state.y) {
                    graphics.window.set_outer_position(PhysicalPosition::new(x, y));
                }
            }
        }
        if !on {
            self.apply_window_level();
        }
        self.redraw_overlays = true;
    }

    /// refid: 8
    fn apply_window_level(&self) {
        if let Some(graphics) = &self.graphics {
            graphics.window.set_window_level(window_level(&self.config.window));
        }
    }

    fn set_adjust(&mut self, change: impl FnOnce(&mut Adjust)) {
        if let Some(image) = self.image_mut() {
            let mut adjust = image.adjust;
            change(&mut adjust);
            if adjust != image.adjust {
                image.set_adjust(adjust);
                self.redraw_all = true;
            }
        }
    }

    fn rotate(&mut self, clockwise: bool) {
        let (window_w, window_h) = self.window_size();
        let Some(image) = self.image_mut() else { return };
        let (old_w, old_h) = image.shown_size();
        image.orient = if clockwise { image.orient.rotated_cw() } else { image.orient.rotated_ccw() };
        let (new_w, new_h) = image.shown_size();
        if self.zoomed {
            let scale = self.view.scale;
            self.view.x += (f64::from(old_w) - f64::from(new_w)) * scale / 2.0;
            self.view.y += (f64::from(old_h) - f64::from(new_h)) * scale / 2.0;
        } else {
            self.view = View::fit(new_w, new_h, window_w, window_h);
        }
        self.redraw_all = true;
    }

    fn fit(&mut self) {
        self.zoomed = false;
        self.place_image();
        self.redraw_all = true;
    }

    fn zoom(&mut self, steps: f64, anchor: Option<(f64, f64)>) {
        let (window_w, window_h) = self.window_size();
        let Some(image) = self.image() else { return };
        let (width, height) = image.shown_size();
        let least = 1.0 / f64::from(width.max(height));
        let most = f64::from(window_w.max(window_h)).max(1.0);
        let scale = (self.view.scale * ZOOM_STEP.powf(steps)).clamp(least.min(self.view.scale), most.max(self.view.scale));
        let (x, y) = anchor.unwrap_or((f64::from(window_w) / 2.0, f64::from(window_h) / 2.0));
        self.view = self.view.zoomed(scale, x, y);
        self.zoomed = true;
        self.redraw_all = true;
    }

    fn save(&mut self) {
        // refid: 329
        if self.image().is_some_and(|image| image.video.is_some() || loader::is_video(&image.path)) {
            return self.notify("Save not supported: video".into());
        }
        let Some(image) = self.image() else { return };
        let (path, file_orient, view_orient, adjust) = (image.path.clone(), image.file_orient, image.orient, image.adjust);
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let result = save::save(&SaveRequest { path: &path, file_orient, view_orient, adjust });
            outbox.send(Message::Saved { path, result });
        });
    }

    /// refid: 9
    fn trash(&mut self) {
        if self.trashing || self.pending_path.is_some() {
            return;
        }
        let Some(path) = self.image().map(|image| image.path.clone()) else { return };
        let mut helper = None;
        if self.video().is_some() {
            if !trash::available() {
                return self.notify(format!("Not moved to trash: {}", trash::NOT_INSTALLED));
            }
            let view = self.view;
            let slideshow_paused = self.slideshow.as_ref().is_some_and(|slideshow| slideshow.paused_after.is_some());
            let Some(image) = self.image_mut() else { return };
            // refid: 294
            let Some(video) = image.video.take() else { return };
            let (Some(still), Some((_, factor))) = (video.still(), video.picture()) else {
                image.video = Some(video);
                return;
            };
            helper = Some(video.pid());
            // refid: 330
            let still_view = frame_view(view, factor, (still.width, still.height));
            image.frames = vec![still];
            image.current = 0;
            let paused = !video.playing() || slideshow_paused;
            let time = if video.ended() { video.duration().unwrap_or(video.time()) } else { video.time() };
            self.resume = Some(Resume { path: path.clone(), time, paused, view });
            self.view = still_view;
            self.redraw_all = true;
        }
        self.trashing = true;
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            if let Some(pid) = helper {
                wait_for_exit(pid);
            }
            let result = trash::move_to_trash(&path);
            outbox.send(Message::Trashed { path, result });
        });
    }

    fn trashed(&mut self, path: PathBuf) {
        let shown = self.current_path().as_ref() == Some(&path);
        let next = if shown {
            self.direction = 1;
            self.neighbour(1).filter(|next| *next != path)
        } else {
            None
        };
        self.entries.retain(|entry| entry.path != path);
        if let Some(slideshow) = &mut self.slideshow {
            if let Some(index) = slideshow.order.iter().position(|entry| *entry == path) {
                slideshow.order.remove(index);
                if index < slideshow.position {
                    slideshow.position -= 1;
                }
            }
        }
        self.kept.take_if(|kept| kept.path == path);
        self.preload.take_if(|preload| preload.job.path == path);
        if self.listing {
            self.trashed.push(path);
        }
        self.notify("Moved to trash".into());
        if !shown {
            return;
        }
        match next {
            Some(next) => {
                self.open(&next, false);
                if let Some(slideshow) = &mut self.slideshow {
                    slideshow.shown_at = Instant::now();
                }
            }
            None => {
                self.set_slideshow(false);
                self.job = None;
                self.preload = None;
                self.content = Content::Empty;
                self.set_title();
                self.redraw_all = true;
            }
        }
    }

    fn toggle(&mut self, toggle: Toggle) {
        match toggle {
            Toggle::AlwaysOnTop => {
                self.config.window.always_on_top = !self.config.window.always_on_top;
                self.apply_window_level();
            }
            Toggle::Slideshow => self.set_slideshow(self.slideshow.is_none()),
            Toggle::Shuffle => {
                self.config.slideshow.shuffle = !self.config.slideshow.shuffle;
                self.rebuild_slideshow_order();
            }
            Toggle::Repeat => {
                self.config.slideshow.repeat = !self.config.slideshow.repeat;
                self.preload_next();
            }
            Toggle::Fullscreen => self.set_fullscreen(!self.config.window.fullscreen),
        }
        self.redraw_overlays = true;
        self.store_config();
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::FitToWindow => self.fit(),
            Action::RotateLeft => self.rotate(false),
            Action::RotateRight => self.rotate(true),
            Action::Save => self.save(),
        }
    }

    fn set_interval(&mut self, interval_ms: u64) {
        self.config.slideshow.interval_ms = interval_ms.max(INTERVAL_MIN_MS);
        self.redraw_overlays = true;
        self.store_config();
    }

    fn set_sort(&mut self, sort_by: SortBy) {
        self.config.sort_by = sort_by;
        loader::sort_entries(&mut self.entries, sort_by);
        self.rebuild_slideshow_order();
        if self.slideshow.is_none() {
            self.preload = None;
            self.preload_next();
        }
        self.store_config();
    }

    fn click(&mut self, hit: Hit) {
        match hit {
            Hit::Toggle(toggle) => self.toggle(toggle),
            Hit::Action(action) => self.act(action),
            Hit::Play | Hit::BarPlay => self.play_video(),
            Hit::Pause | Hit::BarPause => self.pause_video(),
            Hit::Mute => {
                self.toggle_mute();
            }
            Hit::SortField => self.open_list = (self.open_list != Some(List::SortBy)).then_some(List::SortBy),
            Hit::SortChoice(choice) => {
                self.open_list = None;
                self.set_sort(choice);
            }
            Hit::TitleField => self.open_list = (self.open_list != Some(List::WindowTitle)).then_some(List::WindowTitle),
            Hit::TitleChoice(choice) => {
                self.open_list = None;
                self.config.window.title = choice;
                self.set_title();
                self.store_config();
            }
            Hit::Reset => self.set_adjust(|adjust| *adjust = Adjust::default()),
            Hit::Invert => self.set_adjust(|adjust| adjust.invert = !adjust.invert),
            Hit::IntervalField => {
                self.picker = match self.picker {
                    Some(_) => None,
                    None => Some(Picker::new(self.config.slideshow.interval_ms)),
                };
            }
            Hit::PickerUp(field) => {
                if let Some(picker) = &mut self.picker {
                    picker.step(field, true);
                }
            }
            Hit::PickerDown(field) => {
                if let Some(picker) = &mut self.picker {
                    picker.step(field, false);
                }
            }
            Hit::PickerValue(field) => {
                if let Some(picker) = &mut self.picker {
                    picker.focus = Some(field);
                    picker.fresh = true;
                }
            }
            Hit::PickerOk => self.apply_picker(),
            Hit::Background(background) => {
                self.config.window.background = background;
                self.redraw_all = true;
                self.store_config();
            }
            Hit::DialogOpen => {
                if let Some((_, path)) = self.dialog.take() {
                    self.open(&path, true);
                }
                self.redraw_all = true;
            }
            Hit::DialogCancel => {
                self.dialog = None;
                self.redraw_all = true;
            }
            Hit::Slider(_) | Hit::TimeBar | Hit::Panel | Hit::PanelEdge | Hit::Picker | Hit::Dialog => {}
        }
        self.redraw_overlays = true;
    }

    fn apply_picker(&mut self) {
        if let Some(picker) = self.picker.take() {
            self.set_interval(picker.interval_ms());
        }
    }

    fn drag_slider(&mut self, slider: Slider, x: f64) {
        if slider == Slider::Position {
            let values = self.values();
            let layout = Layout::new(&values, self.window_size().0, self.scale());
            let target = self.time_bar(&layout, &values).and_then(|bar| bar.time_at(x));
            if let (Some(scrub), Some(target)) = (self.scrub(), target) {
                scrub.target = Some(target);
                scrub.waiting = true;
                self.send_scrub_seek();
            }
            self.redraw_overlays = true;
            return;
        }
        let Some(position) = self.layout().slider_position(slider, x) else { return };
        match slider {
            Slider::Position => {}
            Slider::Volume => self.set_volume((position * f64::from(crate::config::VOLUME_MAX)).round() as i64),
            Slider::Brightness => self.set_adjust(|adjust| adjust.brightness = ui::position_to_adjust(position)),
            Slider::Contrast => self.set_adjust(|adjust| adjust.contrast = ui::position_to_adjust(position)),
            Slider::Interval => self.set_interval(ui::position_to_interval(position)),
        }
        self.redraw_overlays = true;
    }

    fn video_path(&self) -> Option<&Path> {
        self.image().filter(|image| image.video.is_some()).map(|image| image.path.as_path())
    }

    /// refid: 357
    fn scrub(&mut self) -> Option<&mut Scrub> {
        let current = self.video_path().map(Path::to_path_buf);
        if self.scrub.as_ref().is_some_and(|scrub| Some(&scrub.path) != current.as_ref()) {
            self.scrub = None;
            if self.drag == Drag::Slider(Slider::Position) {
                self.drag = Drag::None;
            }
        }
        self.scrub.as_mut()
    }

    fn start_scrub(&mut self) {
        let Some(path) = self.video_path().map(Path::to_path_buf) else { return };
        let resume = self.video_values().is_some_and(|video| video.playing);
        if resume {
            self.video_command(Playback::pause);
        }
        self.scrub = Some(Scrub { path, resume, target: None, waiting: false });
    }

    /// refid: 358
    fn send_scrub_seek(&mut self) -> Option<Instant> {
        let target = self.scrub().filter(|scrub| scrub.waiting)?.target?;
        if let Some(video) = self.video().filter(|video| video.seeking()) {
            return video.seek_deadline();
        }
        if let Some(scrub) = self.scrub.as_mut() {
            scrub.waiting = false;
        }
        self.video_command(|video| video.seek_to(target));
        None
    }

    /// refid: 359
    fn end_scrub(&mut self) {
        let Some(scrub) = self.scrub().map(|scrub| (scrub.target.filter(|_| scrub.waiting), scrub.resume)) else { return };
        self.scrub = None;
        let (target, resume) = scrub;
        if let Some(target) = target {
            self.video_command(|video| video.seek_to(target));
        }
        if resume && self.video().is_some_and(|video| !video.ended()) {
            self.video_command(Playback::play);
        }
        self.redraw_overlays = true;
    }

    fn step_slider(&mut self, slider: Slider, steps: i32) {
        match slider {
            Slider::Position => {
                self.seek_by(f64::from(steps) * SEEK_STEP);
            }
            Slider::Volume => self.set_volume(i64::from(self.config.sound.volume) + i64::from(steps) * VOLUME_STEP),
            Slider::Brightness => self.set_adjust(|adjust| adjust.brightness = (adjust.brightness + steps).clamp(-100, 100)),
            Slider::Contrast => self.set_adjust(|adjust| adjust.contrast = (adjust.contrast + steps).clamp(-100, 100)),
            Slider::Interval => {
                let change = i64::from(steps) * ui::INTERVAL_STEP_MS as i64;
                let interval = (self.config.slideshow.interval_ms as i64 + change).max(INTERVAL_MIN_MS as i64) as u64;
                self.set_interval(interval);
            }
        }
        self.redraw_overlays = true;
    }

    fn pointer_moved(&mut self, x: f64, y: f64) {
        let previous = self.pointer.replace((x, y));
        // refid: 10
        if self.drag != Drag::Image && previous.is_some_and(|previous| previous != (x, y)) {
            self.panel_until = Some(Instant::now() + PANEL_REST);
            if !self.panel_visible && self.dialog.is_none() {
                self.panel_visible = true;
                self.redraw_overlays = true;
            }
        }
        match self.drag {
            Drag::Image => {
                if let Some((old_x, old_y)) = previous {
                    self.view.x += x - old_x;
                    self.view.y += y - old_y;
                    self.redraw_all = true;
                }
                return;
            }
            Drag::Slider(slider) => return self.drag_slider(slider, x),
            Drag::PanelEdge => {
                let width = self.layout().width_for_edge(x, self.window_size().0);
                if width != self.config.window.panel_width {
                    self.config.window.panel_width = width;
                    self.redraw_overlays = true;
                }
                return;
            }
            Drag::Widget(_) | Drag::None => {}
        }
        let hover = self.hit_at(x, y);
        let on_track = |hit: Option<Hit>| hit == Some(Hit::Slider(Slider::Position));
        if on_track(hover) || on_track(self.hover) {
            self.redraw_overlays = true;
        }
        if hover != self.hover {
            self.hover = hover;
            self.redraw_overlays = true;
            if let Some(graphics) = &self.graphics {
                let cursor = if hover == Some(Hit::PanelEdge) { CursorIcon::EwResize } else { CursorIcon::Default };
                graphics.window.set_cursor(cursor);
            }
        }
        if self.tooltip.take().is_some() {
            self.redraw_overlays = true;
        }
        self.tooltip_due = hover.and_then(Hit::tooltip).map(|_| Instant::now() + TOOLTIP_DELAY);
    }

    fn hide_panel(&mut self) {
        self.panel_visible = false;
        self.open_list = None;
        self.hover = None;
        self.tooltip = None;
        self.tooltip_due = None;
        self.redraw_overlays = true;
    }

    /// refid: 360
    fn drag_lost(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None => return,
            Drag::PanelEdge => self.store_config(),
            Drag::Slider(_) | Drag::Image | Drag::Widget(_) => {}
        }
        self.end_scrub();
        self.redraw_overlays = true;
    }

    fn pointer_left(&mut self) {
        self.pointer = None;
        if self.drag != Drag::None {
            return;
        }
        self.panel_until = Some(Instant::now() + PANEL_REST);
        if self.hover.take().is_some() || self.tooltip.take().is_some() {
            self.redraw_overlays = true;
        }
        self.tooltip_due = None;
    }

    fn button(&mut self, pressed: bool) {
        let Some((x, y)) = self.pointer else { return };
        if pressed {
            let hit = self.hit_at(x, y);
            let on_list = matches!(hit, Some(Hit::SortChoice(_) | Hit::SortField | Hit::TitleChoice(_) | Hit::TitleField));
            if self.open_list.is_some() && !on_list {
                self.open_list = None;
                self.redraw_overlays = true;
            }
            if self.tooltip.take().is_some() {
                self.redraw_overlays = true;
            }
            self.tooltip_due = None;
            self.drag = match hit {
                Some(Hit::Slider(slider)) => {
                    if slider == Slider::Position {
                        self.start_scrub();
                    }
                    self.drag_slider(slider, x);
                    Drag::Slider(slider)
                }
                Some(Hit::PanelEdge) => Drag::PanelEdge,
                Some(hit) => {
                    self.redraw_overlays = true;
                    Drag::Widget(hit)
                }
                None if self.dialog.is_some() => Drag::None,
                None => Drag::Image,
            };
        } else {
            let drag = std::mem::replace(&mut self.drag, Drag::None);
            match drag {
                Drag::Widget(hit) => {
                    if self.hit_at(x, y) == Some(hit) {
                        self.click(hit);
                    }
                    self.redraw_overlays = true;
                }
                Drag::PanelEdge => self.store_config(),
                Drag::Slider(_) | Drag::Image | Drag::None => {}
            }
            self.end_scrub();
            self.pointer_moved(x, y);
        }
    }

    fn wheel(&mut self, steps: f64) {
        let Some((x, y)) = self.pointer else { return };
        match self.hit_at(x, y) {
            Some(Hit::Slider(slider)) => self.step_slider(slider, steps.signum() as i32 * steps.abs().ceil() as i32),
            Some(_) => {}
            None if self.dialog.is_some() => {}
            None => self.zoom(steps, Some((x, y))),
        }
    }

    fn toggle_pause(&mut self) {
        let now = Instant::now();
        if let Some(slideshow) = &mut self.slideshow {
            let paused = match slideshow.paused_after.take() {
                Some(elapsed) => {
                    slideshow.shown_at = now - elapsed;
                    false
                }
                None => {
                    slideshow.paused_after = Some(now - slideshow.shown_at);
                    true
                }
            };
            if let Some(image) = self.image_mut() {
                image.playing = !paused;
                image.next_frame_at = None;
            }
            self.video_command(|video| match paused {
                true => video.pause(),
                false if video.ended() => Ok(()),
                false => video.play(),
            });
        } else if self.video_command(Playback::toggle) {
        } else if let Some(image) = self.image_mut() {
            if image.animated() {
                image.playing = !image.playing;
                image.next_frame_at = None;
            }
        }
    }

    /// refid: 331
    fn play_video(&mut self) {
        if self.slideshow.as_ref().is_some_and(|slideshow| slideshow.paused_after.is_some()) {
            self.toggle_pause();
        }
        if self.video().is_some_and(|video| !video.playing()) {
            self.video_command(Playback::play);
        }
    }

    /// refid: 332
    fn pause_video(&mut self) {
        if self.slideshow.as_ref().is_some_and(|slideshow| slideshow.paused_after.is_none()) {
            self.toggle_pause();
        } else {
            self.video_command(Playback::pause);
        }
    }

    fn step_frame(&mut self, offset: isize) {
        if self.video_command(|video| video.step(offset > 0)) {
            return;
        }
        if let Some(image) = self.image_mut() {
            if image.animated() {
                image.playing = false;
                image.next_frame_at = None;
                image.current = (image.current as isize + offset).rem_euclid(image.frames.len() as isize) as usize;
                self.redraw_all = true;
            }
        }
    }

    fn set_volume(&mut self, volume: i64) {
        let volume = volume.clamp(0, i64::from(crate::config::VOLUME_MAX)) as u32;
        self.config.sound.volume = volume;
        self.video_command(|video| video.set_volume(volume));
        self.store_config();
    }

    fn toggle_mute(&mut self) {
        let mute = !self.config.sound.mute;
        self.config.sound.mute = mute;
        self.video_command(|video| video.set_mute(mute));
        self.store_config();
    }

    fn seek_by(&mut self, seconds: f64) -> bool {
        self.video_command(|video| video.seek_by(seconds))
    }

    /// refid: 295
    fn video_key(&mut self, key: &Key, shift: bool, control: bool) -> bool {
        if self.video().is_none() {
            return false;
        }
        match key {
            Key::Named(NamedKey::ArrowRight) if shift => self.seek_by(SEEK_STEP),
            Key::Named(NamedKey::ArrowLeft) if shift => self.seek_by(-SEEK_STEP),
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) => {
                let step = if matches!(key, Key::Named(NamedKey::ArrowUp)) { VOLUME_STEP } else { -VOLUME_STEP };
                self.set_volume(i64::from(self.config.sound.volume) + step);
                self.notify(format!("Volume {} %", self.config.sound.volume));
                true
            }
            Key::Character(text) if !control && text.eq_ignore_ascii_case("m") => {
                self.toggle_mute();
                self.notify(if self.config.sound.mute { "Mute On" } else { "Mute Off" }.into());
                true
            }
            _ => false,
        }
    }

    fn key(&mut self, key: &Key, event_loop: &ActiveEventLoop) {
        let control = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        if let Some(picker) = self.picker.as_mut().filter(|picker| picker.focus.is_some()) {
            let handled = match key {
                Key::Character(text) if text.len() == 1 && text.as_bytes()[0].is_ascii_digit() => {
                    picker.type_digit(u64::from(text.as_bytes()[0] - b'0'));
                    true
                }
                Key::Named(NamedKey::Backspace) => {
                    picker.erase_digit();
                    true
                }
                Key::Named(NamedKey::Tab) => {
                    picker.focus_next();
                    true
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_picker();
                    true
                }
                _ => false,
            };
            if handled {
                self.redraw_overlays = true;
                return;
            }
        }
        if self.video_key(key, shift, control) {
            return;
        }
        match key {
            Key::Named(NamedKey::Escape) => self.quit(event_loop),
            Key::Named(NamedKey::F11) => {
                self.set_fullscreen(!self.config.window.fullscreen);
                self.store_config();
            }
            Key::Named(NamedKey::ArrowRight) => self.switch(1),
            Key::Named(NamedKey::ArrowLeft) => self.switch(-1),
            Key::Named(NamedKey::Space) => self.toggle_pause(),
            Key::Named(NamedKey::Delete) => self.trash(),
            Key::Named(NamedKey::F5) => self.set_slideshow(self.slideshow.is_none()),
            Key::Character(text) => match text.to_lowercase().as_str() {
                "," => self.step_frame(-1),
                "." => self.step_frame(1),
                "+" => self.zoom(1.0, None),
                "-" => self.zoom(-1.0, None),
                "c" if !control => self.fit(),
                "r" if !control => self.rotate(!shift),
                "d" | "w" if !control => self.switch(1),
                "a" if !control => self.switch(-1),
                "s" if control => self.save(),
                "s" => self.switch(-1),
                "h" if !control => {
                    self.help = !self.help;
                    self.redraw_overlays = true;
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.store_config();
        event_loop.exit();
    }

    fn receive(&mut self) {
        while let Ok(message) = self.inbox.try_recv() {
            match message {
                Message::Frame { job, orient, frame } => {
                    if let Some(preload) = self.preload.as_mut().filter(|preload| preload.job.id == job) {
                        match &mut preload.image {
                            Some(image) => image.frames.push(frame),
                            None => preload.image = Some(Image::new(preload.job.path.clone(), orient, frame)),
                        }
                        self.trim_neighbours();
                    } else if self.job.as_ref().is_some_and(|current| current.id == job) {
                        if let Some(path) = self.pending_path.take() {
                            self.install(Image::new(path, orient, frame));
                        } else if let Some(image) = self.image_mut() {
                            image.frames.push(frame);
                        }
                    }
                }
                Message::Done { job } => {
                    if let Some(preload) = self.preload.as_mut().filter(|preload| preload.job.id == job) {
                        preload.done = true;
                    } else if self.job.as_ref().is_some_and(|current| current.id == job) {
                        self.job = None;
                        if let Some(image) = self.image_mut() {
                            image.loading = false;
                        }
                    }
                }
                Message::Failed { job, reason } => {
                    if let Some(preload) = self.preload.as_mut().filter(|preload| preload.job.id == job) {
                        preload.failed = true;
                    } else if let Some(current) = self.job.take_if(|current| current.id == job) {
                        if self.pending_path.take().is_some() {
                            self.show_failure(current.path.clone(), reason);
                        } else if let Some(image) = self.image_mut() {
                            image.loading = false;
                            self.notify(reason);
                        }
                        self.redraw_all = true;
                    }
                }
                Message::TooLarge { job, width, height, bytes } => {
                    if let Some(preload) = self.preload.as_mut().filter(|preload| preload.job.id == job) {
                        preload.failed = true;
                    } else if let Some(current) = self.job.take_if(|current| current.id == job) {
                        if current.limit < MEMORY_LIMIT {
                            self.pending_path = Some(current.path.clone());
                            self.job = Some(self.start_job(&current.path, MEMORY_LIMIT));
                            continue;
                        }
                        self.pending_path = None;
                        self.content = Content::Empty;
                        self.set_title();
                        let dialog = Dialog { path: current.path.to_string_lossy().into_owned(), width, height, bytes };
                        self.dialog = Some((dialog, current.path.clone()));
                        self.hide_panel();
                        if let Some(slideshow) = &mut self.slideshow {
                            slideshow.paused_after.get_or_insert(Duration::ZERO);
                        }
                        self.redraw_all = true;
                    }
                }
                Message::Folder { folder, mut entries } => {
                    if self.folder.as_ref() == Some(&folder) {
                        // refid: 11
                        entries.retain(|entry| !self.trashed.contains(&entry.path));
                        self.trashed.clear();
                        self.listing = false;
                        loader::sort_entries(&mut entries, self.config.sort_by);
                        self.entries = entries;
                        self.preload_next();
                    }
                }
                Message::Saved { path, result } => {
                    self.kept.take_if(|kept| kept.path == path);
                    self.preload.take_if(|preload| preload.job.path == path);
                    match result {
                    Ok(Saved::Unchanged) => self.notify("No changes".into()),
                    Ok(Saved::OrientationTag) => {
                        if let Some(image) = self.image_mut().filter(|image| image.path == path) {
                            image.file_orient = image.orient;
                        }
                        self.notify("Saved".into());
                    }
                    Ok(Saved::Pixels) => {
                        if self.current_path().as_ref() == Some(&path) {
                            self.pending_path = Some(path.clone());
                            self.job = Some(self.start_job(&path, u64::MAX));
                        }
                        self.notify("Saved".into());
                    }
                    Err(reason) => self.notify(reason),
                    }
                }
                Message::Trashed { path, result } => {
                    self.trashing = false;
                    match result {
                        Ok(()) => {
                            self.resume = None;
                            self.trashed(path);
                        }
                        Err(reason) => {
                            self.notify(format!("Not moved to trash: {reason}"));
                            let stopped = self.image().is_some_and(|image| image.path == path && image.video.is_none());
                            if stopped && loader::is_video(&path) && self.pending_path.is_none() {
                                self.open(&path, false);
                            }
                            self.resume = None;
                        }
                    }
                }
            }
        }
        self.video_events();
    }

    fn shown_for_start(&self) -> Shown {
        let (width, height) = self.window_size();
        if self.zoomed { Shown::Scale(self.view.scale) } else { Shown::Fit(width, height) }
    }

    /// refid: 296
    fn video_events(&mut self) {
        let shown = self.shown_for_start();
        if let Some(starting) = &mut self.starting {
            let result = starting.playback.poll().and_then(|update| match update.size {
                true => starting.playback.show(shown),
                false => Ok(()),
            });
            if let Err(error) = result {
                let Some(starting) = self.starting.take() else { return };
                self.pending_path = None;
                self.show_failure(starting.path, error.to_string());
            } else if starting.playback.has_frame() {
                let Some(starting) = self.starting.take() else { return };
                self.pending_path = None;
                self.video_frame_new = true;
                self.install(Image::from_video(starting.path, starting.playback));
                if let Some(view) = starting.view.filter(|_| self.zoomed) {
                    self.view = view;
                }
            }
        }
        let Some(image) = self.image_mut() else { return };
        let Some(video) = image.video.as_mut() else { return };
        let polled = video.poll();
        let orient = video_orient(video.rotation());
        if image.file_orient != orient {
            image.file_orient = orient;
            image.orient = orient;
        }
        match polled {
            Ok(update) => {
                if update.frame {
                    self.video_frame_new = true;
                    self.redraw_all = true;
                }
                if update.size {
                    if !self.zoomed {
                        self.place_image();
                    }
                    self.redraw_all = true;
                }
                if update.state {
                    self.redraw_overlays = true;
                }
            }
            Err(error) => self.notify(error.to_string()),
        }
    }

    /// refid: 297
    fn sync_video_size(&mut self) {
        let scale = self.view.scale;
        let Some(video) = self.video_mut() else { return };
        if let Err(error) = video.show(Shown::Scale(scale)) {
            self.notify(error.to_string());
        }
    }

    fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut wake: Option<Instant> = None;
        let mut sooner = |at: Instant| wake = Some(wake.map_or(at, |wake| wake.min(at)));

        if let Some(due) = self.tooltip_due {
            if now >= due {
                self.tooltip_due = None;
                if let (Some(tip), Some((x, y))) = (self.hover.and_then(Hit::tooltip), self.pointer) {
                    self.tooltip = Some((tip, x as i32, y as i32));
                    self.redraw_overlays = true;
                }
            } else {
                sooner(due);
            }
        }
        if let Some(due) = self.send_scrub_seek() {
            sooner(due);
        }
        if let Some(until) = self.panel_until.filter(|_| self.panel_visible) {
            let values = self.values();
            let layout = Layout::new(&values, self.window_size().0, self.scale());
            let bar = self.time_bar(&layout, &values);
            let on_panel = self.pointer.is_some_and(|(x, y)| {
                layout.hover_area().contains(x, y) || bar.as_ref().is_some_and(|bar| bar.rect.contains(x, y))
            });
            let held = on_panel || self.picker.is_some() || !matches!(self.drag, Drag::None | Drag::Image);
            if !held && now >= until {
                self.hide_panel();
            } else if !held {
                sooner(until);
            }
        }
        if let Some((_, until)) = &self.notice {
            if now >= *until {
                self.notice = None;
                self.redraw_overlays = true;
            } else {
                sooner(*until);
            }
        }
        if let Some(starting) = &self.starting {
            let deadline = starting.since + FIRST_FRAME_WAIT;
            if now >= deadline {
                if let Some(starting) = self.starting.take() {
                    self.pending_path = None;
                    let seconds = FIRST_FRAME_WAIT.as_secs();
                    self.show_failure(starting.path, format!("The video player sent no picture within {seconds} s"));
                }
            } else {
                sooner(deadline);
            }
        }
        let mut frame_changed = false;
        if let Content::Image(image) = &mut self.content {
            if image.playing && image.animated() {
                let due = *image.next_frame_at.get_or_insert(now + Duration::from_millis(u64::from(image.frames[image.current].delay_ms)));
                if now >= due {
                    let next = image.current + 1;
                    if next < image.frames.len() {
                        image.current = next;
                    } else if !image.loading {
                        image.current = 0;
                        image.played_once = true;
                    }
                    let delay = Duration::from_millis(u64::from(image.frames[image.current].delay_ms));
                    let from = if now - due > delay { now } else { due };
                    image.next_frame_at = Some(from + delay);
                    frame_changed = true;
                }
                if let Some(at) = image.next_frame_at {
                    sooner(at);
                }
            }
        }
        if frame_changed {
            self.redraw_all = true;
        }
        if let Some(slideshow) = &self.slideshow {
            if slideshow.paused_after.is_none() && self.pending_path.is_none() {
                let due = slideshow.shown_at + self.interval();
                // refid: 361
                let animation_runs = self.scrub.is_some()
                    || self.image().is_some_and(|image| match &image.video {
                        Some(video) => !video.ended(),
                        None => (image.animated() || image.loading) && !image.played_once,
                    });
                if now >= due && !animation_runs {
                    self.advance_slideshow();
                    if let Some(slideshow) = &self.slideshow {
                        sooner(slideshow.shown_at + self.interval());
                    }
                } else if now < due {
                    sooner(due);
                }
            }
        }
        wake
    }

    fn redraw(&mut self) {
        let values = self.values();
        let Some(graphics) = &mut self.graphics else { return };
        let (width, height) = graphics.size;
        if let Some(gate) = &self.gate {
            let fills = graphics.window.current_monitor().is_none_or(|monitor| monitor.size() == PhysicalSize::new(width, height));
            if !(gate.reached() && fills) && !gate.expired() {
                return;
            }
            self.timing.gate(gate.waited(), gate.reached());
            self.gate = None;
        }
        let (Some(surface_w), Some(surface_h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else { return };
        if graphics.surface.resize(surface_w, surface_h).is_err() {
            return;
        }
        let Ok(mut buffer) = graphics.surface.buffer_mut() else { return };
        let scale = graphics.scale;
        let bounds = Rect::new(0, 0, width as i32, height as i32);

        let layout = self.panel_visible.then(|| Layout::new(&values, width, scale));
        let bar = values.video.as_ref().zip(layout.as_ref()).map(|(video, layout)| TimeBar::new(video, width, height, Some(layout.panel), scale));
        let dialog_layout = self.dialog.as_ref().map(|(dialog, _)| DialogLayout::new(dialog, width, height, scale));
        let mut overlays = Rect::default();
        if let Some(layout) = &layout {
            overlays = overlays.union(layout.panel);
        }
        if let Some(bar) = &bar {
            overlays = overlays.union(bar.area(width));
        }
        if let Some(dialog_layout) = &dialog_layout {
            overlays = overlays.union(dialog_layout.rect);
        }
        if let Some((tip, x, y)) = self.tooltip {
            overlays = overlays.union(ui::tooltip_rect(tip, x, y, (width as i32, height as i32), scale));
        }
        if self.notice.is_some() {
            overlays = overlays.union(ui::notice_area(width, height, bar.as_ref(), scale));
        }
        if self.help {
            overlays = overlays.union(ui::help_rect(width, height, scale));
        }
        let message = matches!(self.content, Content::Failed { .. });
        let clip = if self.redraw_all || message || buffer.age() != 1 {
            bounds
        } else {
            overlays.union(self.overlays_drawn).intersect(bounds)
        };
        if clip.is_empty() {
            self.redraw_overlays = false;
            return;
        }

        let mut target = Target { pixels: &mut buffer, width: width as usize, height: height as usize };
        let scene = match &self.content {
            Content::Image(image) => match &image.video {
                Some(video) => video.picture().map(|(picture, factor)| {
                    let view = frame_view(self.view, factor, (picture.width, picture.height));
                    Scene { picture, orient: image.orient, view, tone: &image.tone }
                }),
                None => Some(Scene { picture: Picture::of(&image.frames[image.current]), orient: image.orient, view: self.view, tone: &image.tone }),
            },
            _ => None,
        };
        render::draw(&mut target, clip, scene.as_ref(), self.config.window.background);
        if let Content::Failed { name, reason, .. } = &self.content {
            ui::draw_message(&mut target, clip, &mut self.text, name, reason, scale);
        }
        if let Some((notice, _)) = &self.notice {
            ui::draw_notice(&mut target, clip, &mut self.text, notice, bar.as_ref(), scale);
        }
        if self.help {
            ui::draw_help(&mut target, clip, &mut self.text, scale);
        }
        let pressed = match self.drag {
            Drag::Widget(hit) => Some(hit),
            Drag::Slider(slider) => Some(Hit::Slider(slider)),
            _ => None,
        };
        if let Some(bar) = &bar {
            bar.draw(&mut target, clip, &mut self.text, self.pointer.map(|(x, _)| x), self.hover, pressed);
        }
        if let Some(layout) = &layout {
            layout.draw(&mut target, clip, &mut self.text, self.hover, pressed);
        }
        if let (Some(dialog_layout), Some((dialog, _))) = (&dialog_layout, &self.dialog) {
            dialog_layout.draw(&mut target, clip, &mut self.text, dialog, self.hover, pressed);
        }
        if let Some((tip, x, y)) = self.tooltip {
            ui::draw_tooltip(&mut target, clip, &mut self.text, tip, x, y, scale);
        }

        let damage = softbuffer::Rect {
            x: clip.x0 as u32,
            y: clip.y0 as u32,
            width: NonZeroU32::new(clip.width() as u32).unwrap_or(NonZeroU32::MIN),
            height: NonZeroU32::new(clip.height() as u32).unwrap_or(NonZeroU32::MIN),
        };
        graphics.window.pre_present_notify();
        if buffer.present_with_damage(&[damage]).is_err() {
            return;
        }
        self.overlays_drawn = overlays;
        self.redraw_all = false;
        self.redraw_overlays = false;
        let settled = !self.config.window.fullscreen
            || graphics.window.current_monitor().is_none_or(|monitor| monitor.size() == PhysicalSize::new(width, height));
        let reported = match &self.content {
            Content::Image(image) if self.report_image && settled => Some(image.size()),
            _ => None,
        };
        if std::mem::take(&mut self.video_frame_new)
            && let Some((video, (picture, _))) = self.video().and_then(|video| Some((video, video.picture()?)))
        {
            self.timing.video(video.time(), (picture.width, picture.height));
        }
        self.report_image &= !settled;
        self.timing.drawn(reported, (width, height), settled);
        if !self.fonts_warmed && self.pending_path.is_none() {
            self.fonts_warmed = true;
            crate::text::warm();
        }
        if self.settle {
            self.settle();
        }
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        let Some(graphics) = &mut self.graphics else { return };
        if graphics.size == (size.width, size.height) {
            return;
        }
        graphics.size = (size.width, size.height);
        if graphics.window.fullscreen().is_none() && !self.config.window.fullscreen {
            self.config.window.width = Some(size.width);
            self.config.window.height = Some(size.height);
        }
        if !self.zoomed {
            self.place_image();
        }
        self.redraw_all = true;
    }
}

/// refid: 298
fn frame_view(view: View, factor: f64, frame: (u32, u32)) -> View {
    let scale = view.scale * factor;
    let off_by = (scale - 1.0).abs() * f64::from(frame.0.max(frame.1));
    View { scale: if off_by < 1.0 { 1.0 } else { scale }, ..view }
}

/// refid: 333
fn video_orient(degrees: u32) -> Orient {
    (0..degrees / 90).fold(Orient::NORMAL, |orient, _| orient.rotated_cw())
}

/// refid: 299
fn wait_for_exit(pid: u32) {
    let start = Instant::now();
    while Path::new(&format!("/proc/{pid}")).exists() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn window_level(state: &crate::config::WindowState) -> WindowLevel {
    if state.always_on_top && !state.fullscreen { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        let state = &self.config.window;
        let mut attributes = Window::default_attributes().with_title("pixelview");
        attributes = WindowAttributesExtX11::with_name(attributes, "pixelview", "pixelview");
        if state.fullscreen {
            // refid: 12
            if let Some(monitor) = event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next()) {
                attributes = attributes.with_inner_size(monitor.size()).with_position(monitor.position());
            }
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            if let (Some(width), Some(height)) = (state.width, state.height) {
                attributes = attributes.with_inner_size(PhysicalSize::new(width, height));
            }
            if let (Some(x), Some(y)) = (state.x, state.y) {
                attributes = attributes.with_position(PhysicalPosition::new(x, y));
            }
        }
        attributes = attributes.with_window_level(window_level(state));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("pixelview: {error}");
                return event_loop.exit();
            }
        };
        if state.fullscreen {
            let waker = self.outbox.waker.clone();
            self.gate = Gate::new(&window, move || {
                if let Some(waker) = waker.get() {
                    let _ = waker.send_event(());
                }
            });
        }
        let surface = softbuffer::Context::new(window.clone()).and_then(|context| softbuffer::Surface::new(&context, window.clone()));
        let surface = match surface {
            Ok(surface) => surface,
            Err(error) => {
                eprintln!("pixelview: {error}");
                return event_loop.exit();
            }
        };
        let size = window.inner_size();
        let scale = (window.scale_factor().round() as i32).max(1);
        self.graphics = Some(Graphics { window, surface, size: (size.width, size.height), scale });
        self.place_image();
        self.set_title();
        self.receive();
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        self.receive();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.quit(event_loop),
            WindowEvent::RedrawRequested => {
                self.redraw_all = true;
                self.redraw();
            }
            WindowEvent::Resized(size) => self.resized(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(graphics) = &mut self.graphics {
                    graphics.scale = (scale_factor.round() as i32).max(1);
                    self.redraw_all = true;
                }
            }
            WindowEvent::Moved(position) => {
                let windowed = self.graphics.as_ref().is_some_and(|graphics| graphics.window.fullscreen().is_none());
                if windowed && !self.config.window.fullscreen {
                    self.config.window.x = Some(position.x);
                    self.config.window.y = Some(position.y);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.timing.input("key");
                self.key(&event.logical_key, event_loop);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.timing.input("pointer");
                self.pointer_moved(position.x, position.y);
            }
            WindowEvent::CursorLeft { .. } => self.pointer_left(),
            WindowEvent::Focused(false) => self.drag_lost(),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.timing.input("button");
                self.button(state == ElementState::Pressed);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.timing.input("wheel");
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => f64::from(lines),
                    MouseScrollDelta::PixelDelta(position) => position.y / WHEEL_PIXELS_PER_STEP,
                };
                if steps != 0.0 {
                    self.wheel(steps);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.receive();
        let mut wake = self.tick(Instant::now());
        self.sync_video_size();
        if self.redraw_all || self.redraw_overlays {
            self.redraw();
        } else if !self.trashing {
            self.timing.forget_input();
        }
        if let Some(gate) = &self.gate {
            wake = Some(wake.map_or(gate.deadline(), |at| at.min(gate.deadline())));
        }
        event_loop.set_control_flow(match wake {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    /// refid: 334
    #[test]
    fn a_fitted_frame_is_drawn_at_scale_one() {
        let cases = [((1920, 1080), (1920, 1080)), ((1080, 1920), (1920, 1080)), ((1920, 1080), (1920, 1000)), ((3840, 2160), (1600, 1000))];
        let turned = [((1920, 1080), (1920, 1080)), ((3840, 2160), (1920, 1000))];
        let mut failed = Vec::new();
        for (native, window, rotation) in cases.into_iter().map(|(native, window)| (native, window, 0)).chain(turned.into_iter().map(|(native, window)| (native, window, 90))) {
            let (shown_w, shown_h) = if rotation == 90 { (native.1, native.0) } else { native };
            let view = View::fit(shown_w, shown_h, window.0, window.1);
            let frame = crate::playback::frame_size(native, view.scale);
            let factor = f64::from(native.0) / f64::from(frame.0);
            let scale = frame_view(view, factor, frame).scale;
            eprintln!("video {native:?} window {window:?}: frame {frame:?}, frame view scale {scale}");
            if scale != 1.0 {
                failed.push((native, window, scale));
            }
        }
        assert!(failed.is_empty(), "averaged instead of copied: {failed:?}");
    }
}
