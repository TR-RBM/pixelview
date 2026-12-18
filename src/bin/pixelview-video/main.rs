//! refid: 167

mod mpv;
// refid: 168
#[allow(dead_code)]
#[path = "../../video/protocol.rs"]
mod protocol;
#[allow(dead_code)]
#[path = "../../video/shm.rs"]
mod shm;

use std::ffi::{c_int, c_void};
use std::io::{BufRead, Write};
use std::os::fd::{FromRawFd, RawFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use mpv::{Player, RenderContext, RenderParam};
use protocol::{Command, Event, Seek};

const USAGE: &str = "Usage: pixelview-video --shm-fd FD --command-fd FD --slots N --slot-bytes BYTES --size WxH [--ao NAME] [--libmpv FILE] [--threads N] [--block yes|no] -- FILE

Started by pixelview, which reads its frames from shared memory.";

/// refid: 169
const DECODER_THREADS: u32 = 4;

struct Arguments {
    shm_fd: RawFd,
    command_fd: RawFd,
    slots: usize,
    slot_bytes: usize,
    width: u32,
    height: u32,
    audio_output: Option<String>,
    libmpv: String,
    threads: u32,
    block: bool,
    file: PathBuf,
}

fn parse_arguments() -> Result<Arguments, String> {
    let mut arguments = std::env::args_os().skip(1);
    let mut shm_fd = None;
    let mut command_fd = None;
    let mut slots = None;
    let mut slot_bytes = None;
    let mut size = None;
    let mut audio_output = None;
    let mut libmpv = "libmpv.so.2".to_string();
    let mut threads = DECODER_THREADS;
    let mut block = false;
    let mut file = None;
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy().into_owned();
        if name == "--" {
            file = arguments.next().map(PathBuf::from);
            break;
        }
        let value = arguments.next().map(|value| value.to_string_lossy().into_owned()).ok_or(format!("{name} needs a value\n\n{USAGE}"))?;
        let invalid = || format!("Invalid value for {name}: {value}");
        match name.as_str() {
            "--shm-fd" => shm_fd = Some(value.parse().map_err(|_| invalid())?),
            "--command-fd" => command_fd = Some(value.parse().map_err(|_| invalid())?),
            "--slots" => slots = Some(value.parse().map_err(|_| invalid())?),
            "--slot-bytes" => slot_bytes = Some(value.parse().map_err(|_| invalid())?),
            "--size" => {
                let (width, height) = value.split_once('x').ok_or_else(invalid)?;
                size = Some((width.parse().map_err(|_| invalid())?, height.parse().map_err(|_| invalid())?));
            }
            "--ao" => audio_output = Some(value),
            "--libmpv" => libmpv = value,
            "--threads" => threads = value.parse().map_err(|_| invalid())?,
            "--block" => block = value == "yes",
            _ => return Err(format!("Unknown option {name}\n\n{USAGE}")),
        }
    }
    let missing = |what: &str| format!("Missing {what}\n\n{USAGE}");
    let (width, height) = size.ok_or_else(|| missing("--size"))?;
    Ok(Arguments {
        shm_fd: shm_fd.ok_or_else(|| missing("--shm-fd"))?,
        command_fd: command_fd.ok_or_else(|| missing("--command-fd"))?,
        slots: slots.filter(|&slots| slots > 0).ok_or_else(|| missing("--slots"))?,
        slot_bytes: slot_bytes.ok_or_else(|| missing("--slot-bytes"))?,
        width,
        height,
        audio_output,
        libmpv,
        threads,
        block,
        file: file.ok_or_else(|| missing("FILE"))?,
    })
}

/// refid: 170
fn emit(event: &Event) {
    let mut output = std::io::stdout().lock();
    if output.write_all(event.line().as_bytes()).and_then(|_| output.flush()).is_err() {
        std::process::exit(0);
    }
}

fn fail(text: String) -> ! {
    emit(&Event::Error(text));
    std::process::exit(1);
}

enum RenderMessage {
    Update,
    Release(usize),
    Size(u32, u32),
    Paused(bool),
    Quit,
}

struct Shared {
    /// refid: 171
    time: Mutex<FrameTime>,
    time_changed: Condvar,
    quit: AtomicBool,
    /// refid: 233
    pictured: AtomicBool,
}

/// refid: 234
#[derive(Clone, Copy)]
struct FrameTime {
    seconds: f64,
    /// refid: 235
    changes: u64,
    /// refid: 236
    seeking: bool,
}

/// refid: 237
const TIME_WAIT: Duration = Duration::from_millis(100);

impl Shared {
    fn lock_time(&self) -> std::sync::MutexGuard<'_, FrameTime> {
        self.time.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// refid: 238
    fn set_time(&self, seconds: f64, restart: bool) {
        let mut time = self.lock_time();
        if restart || (!time.seeking && seconds != time.seconds) {
            *time = FrameTime { seconds, changes: time.changes + 1, seeking: false };
            self.time_changed.notify_all();
        }
    }

    fn seek_started(&self) {
        self.lock_time().seeking = true;
    }

    /// refid: 239
    fn time_after(&self, seen: u64, wait: Duration) -> FrameTime {
        let time = self.lock_time();
        let (time, _) = self.time_changed.wait_timeout_while(time, wait, |time| time.changes <= seen).unwrap_or_else(|poisoned| poisoned.into_inner());
        *time
    }
}

unsafe extern "C" fn on_update(context: *mut c_void) {
    let sender = unsafe { &*(context as *const Sender<RenderMessage>) };
    let _ = sender.send(RenderMessage::Update);
}

struct Renderer {
    api: &'static mpv::Api,
    context: RenderContext,
}

unsafe impl Send for Renderer {}

struct Slots {
    memory: shm::Mapping,
    slot_bytes: usize,
    held_by_viewer: Vec<bool>,
    next: usize,
}

impl Slots {
    fn free(&mut self) -> Option<usize> {
        let count = self.held_by_viewer.len();
        let slot = (0..count).map(|step| (self.next + step) % count).find(|&slot| !self.held_by_viewer[slot])?;
        self.next = (slot + 1) % count;
        Some(slot)
    }
}

impl Renderer {
    /// refid: 172
    fn next_is_redraw(&self) -> bool {
        let mut info = mpv::RenderFrameInfo { flags: 0, target_time: 0 };
        let parameter = RenderParam { kind: mpv::RENDER_PARAM_NEXT_FRAME_INFO, data: (&raw mut info).cast() };
        let code = unsafe { (self.api.mpv_render_context_get_info)(self.context, parameter) };
        code >= 0 && info.flags & mpv::RENDER_FRAME_INFO_REDRAW != 0
    }

    /// refid: 173
    fn skip(&self, block: bool) {
        let mut skip: c_int = 1;
        let mut block = block as c_int;
        let mut parameters = [
            RenderParam { kind: mpv::RENDER_PARAM_SKIP_RENDERING, data: (&raw mut skip).cast() },
            RenderParam { kind: mpv::RENDER_PARAM_BLOCK_FOR_TARGET_TIME, data: (&raw mut block).cast() },
            RenderParam { kind: mpv::RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
        ];
        unsafe { (self.api.mpv_render_context_render)(self.context, parameters.as_mut_ptr()) };
    }

    fn render(&self, pixels: *mut u8, width: u32, height: u32, block: bool) {
        let mut size = [width as c_int, height as c_int];
        let mut stride = protocol::stride_bytes(width);
        let mut block = block as c_int;
        let mut parameters = [
            RenderParam { kind: mpv::RENDER_PARAM_SW_SIZE, data: size.as_mut_ptr().cast() },
            RenderParam { kind: mpv::RENDER_PARAM_SW_FORMAT, data: c"bgr0".as_ptr().cast_mut().cast() },
            RenderParam { kind: mpv::RENDER_PARAM_SW_STRIDE, data: (&raw mut stride).cast() },
            RenderParam { kind: mpv::RENDER_PARAM_SW_POINTER, data: pixels.cast() },
            RenderParam { kind: mpv::RENDER_PARAM_BLOCK_FOR_TARGET_TIME, data: (&raw mut block).cast() },
            RenderParam { kind: mpv::RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
        ];
        let code = unsafe { (self.api.mpv_render_context_render)(self.context, parameters.as_mut_ptr()) };
        if code < 0 {
            fail(format!("The video could not be drawn: {}", self.api.error_text(code)));
        }
    }
}

/// refid: 174
const PAUSE_SETTLE: Duration = Duration::from_millis(50);

fn render_loop(renderer: Renderer, mut slots: Slots, inbox: Receiver<RenderMessage>, size: (u32, u32), block: bool, shared: Arc<Shared>) {
    let (mut width, mut height) = size;
    let mut frame_pending = false;
    let mut resize_pending = false;
    let mut delivered: Option<(u32, u32)> = None;
    let mut pause_settle: Option<Instant> = None;
    let mut time_seen = 0;
    loop {
        let first = match pause_settle.filter(|_| !frame_pending) {
            Some(deadline) => match inbox.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(message) => Some(message),
                Err(_) => return,
            },
        };
        let mut update = false;
        for message in first.into_iter().chain(inbox.try_iter()) {
            match message {
                RenderMessage::Update => update = true,
                RenderMessage::Release(slot) => match slots.held_by_viewer.get_mut(slot) {
                    Some(held) => *held = false,
                    None => eprintln!("pixelview-video: release of slot {slot}, which does not exist"),
                },
                RenderMessage::Size(new_width, new_height) => {
                    if new_width == 0 || new_height == 0 || protocol::stride_bytes(new_width) * new_height as usize > slots.slot_bytes {
                        eprintln!("pixelview-video: size {new_width}x{new_height} does not fit a slot");
                    } else {
                        (width, height) = (new_width, new_height);
                        resize_pending |= delivered.is_some();
                    }
                }
                RenderMessage::Paused(true) => pause_settle = Some(Instant::now() + PAUSE_SETTLE),
                RenderMessage::Paused(false) => {
                    pause_settle = None;
                    emit(&Event::Paused(false));
                }
                RenderMessage::Quit => return,
            }
        }
        if update {
            if let Some(deadline) = &mut pause_settle {
                *deadline = Instant::now() + PAUSE_SETTLE;
            }
            if unsafe { (renderer.api.mpv_render_context_update)(renderer.context) } & mpv::RENDER_UPDATE_FRAME != 0 {
                frame_pending = true;
            }
        }
        if frame_pending && !resize_pending && delivered == Some((width, height)) && renderer.next_is_redraw() {
            renderer.skip(block);
            frame_pending = false;
        }
        if frame_pending || resize_pending {
            if let Some(slot) = slots.free() {
                // refid: 240
                let new_picture = frame_pending && !renderer.next_is_redraw();
                let mut time = shared.time_after(time_seen, Duration::ZERO);
                renderer.render(unsafe { slots.memory.as_ptr().add(slot * slots.slot_bytes) }, width, height, block);
                if new_picture {
                    if time.changes <= time_seen {
                        time = shared.time_after(time_seen, TIME_WAIT);
                    }
                    time_seen = time.changes;
                }
                let time = time.seconds;
                frame_pending = false;
                resize_pending = false;
                delivered = Some((width, height));
                slots.held_by_viewer[slot] = true;
                shared.pictured.store(true, Ordering::Release);
                emit(&Event::Frame { slot, width, height, stride: protocol::stride_bytes(width), time });
            }
        }
        if !frame_pending && pause_settle.is_some_and(|deadline| Instant::now() >= deadline) {
            pause_settle = None;
            emit(&Event::Paused(true));
        }
    }
}

fn stats(player: Player) -> Event {
    let count = |name: &str| player.integer(name).unwrap_or(0).max(0) as u64;
    Event::Stats(protocol::Stats {
        avsync: player.double("avsync").unwrap_or(f64::NAN),
        dropped_by_output: count("frame-drop-count"),
        dropped_by_decoder: count("decoder-frame-drop-count"),
        delayed: count("vo-delayed-frame-count"),
        volume: player.double("volume").unwrap_or(f64::NAN),
        mute: player.flag("mute").unwrap_or(false),
    })
}

fn read_commands(input: std::fs::File, player: Player, render: Sender<RenderMessage>, shared: Arc<Shared>) {
    for line in std::io::BufReader::new(input).lines() {
        let Ok(line) = line else { break };
        let Some(command) = Command::parse(&line) else {
            eprintln!("pixelview-video: unknown command: {line}");
            continue;
        };
        match command {
            Command::Size { width, height } => {
                let _ = render.send(RenderMessage::Size(width, height));
            }
            Command::Release(slot) => {
                let _ = render.send(RenderMessage::Release(slot));
            }
            Command::Play => player.command(&["set", "pause", "no"]),
            Command::Pause => player.command(&["set", "pause", "yes"]),
            Command::Seek { seconds, mode: Seek::Absolute } => player.command(&["seek", &seconds.to_string(), "absolute+exact"]),
            Command::Seek { seconds, mode: Seek::Relative } => player.command(&["seek", &seconds.to_string(), "relative+exact"]),
            Command::Seek { seconds, mode: Seek::Keyframe } => player.command(&["seek", &seconds.to_string(), "absolute+keyframes"]),
            Command::StepForward => player.command(&["frame-step"]),
            Command::StepBack => player.command(&["frame-step", "-1", "seek"]),
            Command::Volume(percent) => player.command(&["set", "volume", &percent.to_string()]),
            Command::Mute(on) => player.command(&["set", "mute", if on { "yes" } else { "no" }]),
            Command::Stats => emit(&stats(player)),
            Command::Quit => break,
        }
    }
    shared.quit.store(true, Ordering::Release);
    let _ = render.send(RenderMessage::Quit);
    player.wake();
}

const OBSERVE_DURATION: u64 = 1;
const OBSERVE_WIDTH: u64 = 2;
const OBSERVE_HEIGHT: u64 = 3;
const OBSERVE_PAUSE: u64 = 4;
const OBSERVE_END: u64 = 5;
const OBSERVE_TIME: u64 = 6;
const OBSERVE_ROTATE: u64 = 7;

/// refid: 241
const NO_PICTURE_LIMIT: f64 = 3.0;

fn no_picture() -> ! {
    fail(format!("The video shows no picture: none could be decoded in the first {NO_PICTURE_LIMIT} s"))
}

/// refid: 242
fn video_size(player: Player) -> Option<(u32, u32)> {
    let side = |name: &str| player.integer(name).and_then(|side| u32::try_from(side).ok()).filter(|side| (1..=protocol::MAX_SIDE).contains(side));
    Some((side("dwidth")?, side("dheight")?))
}

fn event_loop(player: Player, shared: &Shared, render: &Sender<RenderMessage>) {
    let mut size = None;
    let mut rotation = 0;
    let mut restarted_at = 0.0;
    loop {
        let event = unsafe { &*(player.api.mpv_wait_event)(player.handle, -1.0) };
        if shared.quit.load(Ordering::Acquire) {
            return;
        }
        match event.event_id {
            mpv::EVENT_SHUTDOWN => return,
            mpv::EVENT_END_FILE => {
                let end = unsafe { &*(event.data as *const mpv::EventEndFile) };
                if end.reason == mpv::END_FILE_REASON_ERROR {
                    fail(format!("The video could not be played: {}", player.api.error_text(end.error)));
                }
            }
            mpv::EVENT_SEEK => shared.seek_started(),
            mpv::EVENT_PLAYBACK_RESTART => {
                if let Some(seconds) = player.double("time-pos") {
                    shared.set_time(seconds, true);
                    restarted_at = seconds;
                    emit(&Event::Position(seconds));
                }
            }
            mpv::EVENT_PROPERTY_CHANGE => {
                let property = unsafe { &*(event.data as *const mpv::EventProperty) };
                if property.data.is_null() {
                    continue;
                }
                let double = || unsafe { *(property.data as *const f64) };
                let flag = || unsafe { *(property.data as *const c_int) } != 0;
                match event.reply_userdata {
                    OBSERVE_DURATION => emit(&Event::Duration(double())),
                    OBSERVE_WIDTH | OBSERVE_HEIGHT => {
                        let now = video_size(player);
                        if now.is_some() && now != size {
                            size = now;
                            let (width, height) = now.unwrap_or_default();
                            emit(&Event::VideoSize { width, height });
                        }
                    }
                    // refid: 335
                    OBSERVE_ROTATE => {
                        let degrees = unsafe { *(property.data as *const i64) }.rem_euclid(360);
                        let now = if degrees % 90 == 0 { degrees as u32 } else { 0 };
                        if now != rotation {
                            rotation = now;
                            emit(&Event::Rotation(rotation));
                        }
                    }
                    OBSERVE_PAUSE => {
                        let _ = render.send(RenderMessage::Paused(flag()));
                    }
                    OBSERVE_END if flag() => {
                        if !shared.pictured.load(Ordering::Acquire) {
                            no_picture();
                        }
                        emit(&Event::EndOfFile);
                    }
                    OBSERVE_TIME => {
                        shared.set_time(double(), false);
                        if double() - restarted_at >= NO_PICTURE_LIMIT && !shared.pictured.load(Ordering::Acquire) {
                            no_picture();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn main() {
    // refid: 243
    if let Err(error) = std::fs::write("/proc/self/oom_score_adj", "1000") {
        eprintln!("pixelview-video: oom_score_adj: {error}");
    }
    let arguments = parse_arguments().unwrap_or_else(|text| fail(text));

    let length = arguments.slot_bytes.checked_mul(arguments.slots).unwrap_or(usize::MAX);
    let file = unsafe { std::fs::File::from_raw_fd(arguments.shm_fd) };
    let available = file.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    if (available as u128) < length as u128 {
        fail(format!("The shared memory holds {available} bytes, {length} are needed"));
    }
    let memory = shm::Mapping::new(arguments.shm_fd, length, true).unwrap_or_else(|error| fail(format!("The shared memory could not be mapped: {error}")));
    drop(file);

    let api = mpv::load(&arguments.libmpv).unwrap_or_else(|text| fail(text));
    let handle = unsafe { (api.mpv_create)() };
    if handle.is_null() {
        fail("libmpv could not create a player".into());
    }
    let player = Player { api, handle };
    let threads = arguments.threads.to_string();
    let mut options = vec![
        ("config", "no"),
        ("terminal", "no"),
        ("load-scripts", "no"),
        ("osc", "no"),
        ("ytdl", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("vo", "libmpv"),
        ("hwdec", "no"),
        ("keep-open", "yes"),
        // refid: 244
        ("access-references", "no"),
        ("load-unsafe-playlists", "no"),
        ("directory-mode", "ignore"),
        ("autocreate-playlist", "no"),
        ("autoload-files", "no"),
        ("audio-client-name", "pixelview"),
        ("vd-lavc-threads", &threads),
        // refid: 175
        ("zimg-threads", "1"),
    ];
    if let Some(output) = &arguments.audio_output {
        options.push(("ao", output));
    }
    // refid: 176
    if !arguments.block {
        options.push(("video-timing-offset", "0"));
    }
    for (name, value) in options {
        player.set_option(name, value).unwrap_or_else(|text| fail(text));
    }
    let code = unsafe { (api.mpv_initialize)(handle) };
    if code < 0 {
        fail(format!("libmpv could not start: {}", api.error_text(code)));
    }

    let mut context: RenderContext = std::ptr::null_mut();
    let mut create = [
        RenderParam { kind: mpv::RENDER_PARAM_API_TYPE, data: c"sw".as_ptr().cast_mut().cast() },
        RenderParam { kind: mpv::RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
    ];
    let code = unsafe { (api.mpv_render_context_create)(&mut context, handle, create.as_mut_ptr()) };
    if code < 0 {
        fail(format!("libmpv could not set up software rendering: {}", api.error_text(code)));
    }
    let (render_sender, render_inbox) = mpsc::channel();
    let callback_sender: &'static Sender<RenderMessage> = Box::leak(Box::new(render_sender.clone()));
    unsafe {
        (api.mpv_render_context_set_update_callback)(context, Some(on_update), (callback_sender as *const Sender<RenderMessage>).cast_mut().cast())
    };

    player.observe(OBSERVE_DURATION, "duration", mpv::FORMAT_DOUBLE);
    player.observe(OBSERVE_WIDTH, "dwidth", mpv::FORMAT_INT64);
    player.observe(OBSERVE_HEIGHT, "dheight", mpv::FORMAT_INT64);
    player.observe(OBSERVE_PAUSE, "pause", mpv::FORMAT_FLAG);
    player.observe(OBSERVE_END, "eof-reached", mpv::FORMAT_FLAG);
    player.observe(OBSERVE_TIME, "time-pos", mpv::FORMAT_DOUBLE);
    player.observe(OBSERVE_ROTATE, "video-params/rotate", mpv::FORMAT_INT64);
    player.command(&["loadfile", &arguments.file.to_string_lossy()]);

    let shared = Arc::new(Shared { time: Mutex::new(FrameTime { seconds: 0.0, changes: 0, seeking: false }), time_changed: Condvar::new(), quit: AtomicBool::new(false), pictured: AtomicBool::new(false) });
    let slots = Slots { memory, slot_bytes: arguments.slot_bytes, held_by_viewer: vec![false; arguments.slots], next: 0 };
    let renderer = Renderer { api, context };
    let size = (arguments.width, arguments.height);
    let block = arguments.block;
    let render_shared = shared.clone();
    let render_thread = std::thread::Builder::new()
        .name("render".into())
        .spawn(move || render_loop(renderer, slots, render_inbox, size, block, render_shared))
        .unwrap_or_else(|error| fail(format!("No render thread: {error}")));
    let commands = unsafe { std::fs::File::from_raw_fd(arguments.command_fd) };
    let command_shared = shared.clone();
    std::thread::Builder::new()
        .name("commands".into())
        .spawn(move || read_commands(commands, player, render_sender, command_shared))
        .unwrap_or_else(|error| fail(format!("No command thread: {error}")));

    event_loop(player, &shared, callback_sender);
    let _ = callback_sender.send(RenderMessage::Quit);
    let _ = render_thread.join();
    unsafe {
        (api.mpv_render_context_free)(context);
        (api.mpv_terminate_destroy)(handle);
    }
}
