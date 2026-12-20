//! refid: 208
// refid: 325
#![cfg_attr(not(test), expect(dead_code, reason = "the tests use these parts of the client"))]

pub mod protocol;
pub mod shm;
#[cfg(test)]
mod tests;

use std::ffi::c_int;
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use protocol::{Seek, Stats};
use shm::Mapping;

pub const HELPER: &str = "pixelview-video";

/// refid: 210
pub const SLOTS: usize = 3;

/// refid: 211
const QUIT_WAIT: Duration = Duration::from_secs(2);

/// refid: 212
const EXIT_WAIT: Duration = Duration::from_secs(1);

/// refid: 273
const EVENT_QUEUE: usize = 64;

/// refid: 274
const REQUESTED_SIZES: usize = 64;

pub struct Options {
    pub width: u32,
    pub height: u32,
    /// refid: 213
    pub max_width: u32,
    pub max_height: u32,
    /// refid: 214
    pub helper: Option<PathBuf>,
    /// refid: 215
    pub audio_output: Option<String>,
    /// refid: 216
    pub libmpv: Option<String>,
    pub decoder_threads: Option<u32>,
    /// refid: 217
    pub block_for_target_time: Option<bool>,
    /// refid: 218
    pub wake: Option<Box<dyn Fn() + Send>>,
}

impl Options {
    pub fn new(width: u32, height: u32) -> Options {
        Options {
            width,
            height,
            max_width: width,
            max_height: height,
            helper: None,
            audio_output: None,
            libmpv: None,
            decoder_threads: None,
            block_for_target_time: None,
            wake: None,
        }
    }
}

/// refid: 275
#[derive(Debug)]
struct Link {
    commands: Mutex<Option<File>>,
    held: Mutex<[bool; SLOTS]>,
    /// refid: 276
    stuck: AtomicBool,
}

impl Link {
    /// refid: 277
    fn send(&self, command: &protocol::Command) -> bool {
        let mut commands = self.commands.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(pipe) = commands.as_mut() else { return false };
        let line = command.line();
        debug_assert!(line.len() <= protocol::MAX_LINE);
        match pipe.write(line.as_bytes()) {
            Ok(written) => written == line.len(),
            Err(error) => {
                if error.kind() == ErrorKind::WouldBlock {
                    self.stuck.store(true, Ordering::Relaxed);
                }
                false
            }
        }
    }

    fn release(&self, slot: usize) {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())[slot] = false;
        self.send(&protocol::Command::Release(slot));
    }
}

/// refid: 219
#[derive(Debug)]
pub struct Frame {
    link: Arc<Link>,
    slot: usize,
    pub width: u32,
    pub height: u32,
    /// refid: 220
    pub stride: usize,
    /// refid: 221
    pub time: f64,
}

impl Drop for Frame {
    fn drop(&mut self) {
        self.link.release(self.slot);
    }
}

#[derive(Debug)]
pub enum Event {
    Frame(Frame),
    VideoSize { width: u32, height: u32 },
    Rotation(u32),
    Duration(f64),
    Position(f64),
    Paused(bool),
    EndOfFile,
    Stats(Stats),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    HelperMissing(PathBuf),
    NotAFile(PathBuf),
    Start(String),
    SharedMemory(String),
    SizeTooLarge { width: u32, height: u32, max_width: u32, max_height: u32 },
    EmptySize { width: u32, height: u32 },
    /// refid: 278
    InvalidValue(String),
    /// refid: 222
    Helper(String),
    Ended(String),
    NotResponding,
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::HelperMissing(path) => write!(formatter, "The video player {} was not found", path.display()),
            Error::NotAFile(path) => write!(formatter, "{} is not a video file", path.display()),
            Error::Start(reason) => write!(formatter, "The video player could not be started: {reason}"),
            Error::SharedMemory(reason) => write!(formatter, "Memory for video frames could not be set up: {reason}"),
            Error::SizeTooLarge { width, height, max_width, max_height } => {
                write!(formatter, "Video size {width} x {height} is larger than the {max_width} x {max_height} set up")
            }
            Error::EmptySize { width, height } => write!(formatter, "Video size {width} x {height} is empty"),
            Error::InvalidValue(text) => formatter.write_str(text),
            Error::Helper(text) => formatter.write_str(text),
            Error::Ended(status) => write!(formatter, "The video player ended unexpectedly ({status})"),
            Error::NotResponding => formatter.write_str("The video player stopped responding"),
            Error::Protocol(line) => write!(formatter, "The video player sent an unknown message: {line}"),
        }
    }
}

enum Message {
    Event(protocol::Event),
    Unknown(String),
    /// refid: 279
    Closed(Option<String>),
}

pub struct Video {
    link: Arc<Link>,
    child: Option<Child>,
    inbox: Receiver<Message>,
    mapping: Mapping,
    slot_bytes: usize,
    max_width: u32,
    max_height: u32,
    requested: Vec<(u32, u32)>,
    failure: Option<Error>,
}

fn default_helper() -> Result<PathBuf, Error> {
    let program = std::env::current_exe().map_err(|error| Error::Start(format!("the path of pixelview is unknown: {error}")))?;
    Ok(program.with_file_name(HELPER))
}

#[repr(C)]
struct SignalInfo {
    number: c_int,
    errno: c_int,
    code: c_int,
    padding: c_int,
    pid: c_int,
    uid: u32,
    status: c_int,
    rest: [u8; 100],
}

unsafe extern "C" {
    fn waitid(kind: c_int, id: u32, info: *mut SignalInfo, options: c_int) -> c_int;
}

const P_PID: c_int = 1;
const WNOHANG: c_int = 1;
const WEXITED: c_int = 4;
const WNOWAIT: c_int = 0x0100_0000;
const CLD_EXITED: c_int = 1;

/// refid: 280
fn exit_status(pid: u32) -> Option<String> {
    let start = Instant::now();
    while start.elapsed() < EXIT_WAIT {
        let mut info = SignalInfo { number: 0, errno: 0, code: 0, padding: 0, pid: 0, uid: 0, status: 0, rest: [0; 100] };
        if unsafe { waitid(P_PID, pid, &mut info, WEXITED | WNOHANG | WNOWAIT) } < 0 {
            return None;
        }
        if info.pid != 0 {
            return Some(match info.code {
                CLD_EXITED => format!("exit status {}", info.status),
                _ => format!("killed by signal {}", info.status),
            });
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

enum Line {
    Text,
    TooLong,
    End,
}

/// refid: 281
fn read_line(reader: &mut BufReader<ChildStdout>, line: &mut Vec<u8>) -> Line {
    line.clear();
    loop {
        let buffer = match reader.fill_buf() {
            Ok([]) | Err(_) => return Line::End,
            Ok(buffer) => buffer,
        };
        let (taken, complete) = match buffer.iter().position(|&byte| byte == b'\n') {
            Some(at) => (at, true),
            None => (buffer.len(), false),
        };
        if line.len() + taken > protocol::MAX_LINE {
            return Line::TooLong;
        }
        line.extend_from_slice(&buffer[..taken]);
        reader.consume(taken + complete as usize);
        if complete {
            return Line::Text;
        }
    }
}

fn read_events(output: ChildStdout, pid: u32, sender: SyncSender<Message>, wake: Option<Box<dyn Fn() + Send>>) {
    let mut reader = BufReader::with_capacity(protocol::MAX_LINE, output);
    let mut line = Vec::with_capacity(256);
    loop {
        let message = match read_line(&mut reader, &mut line) {
            Line::Text => match std::str::from_utf8(&line) {
                Ok(text) => match protocol::Event::parse(text) {
                    Some(event) => Message::Event(event),
                    None => Message::Unknown(text.chars().take(200).collect()),
                },
                Err(_) => Message::Unknown("output that is not UTF-8".into()),
            },
            Line::TooLong => Message::Unknown(format!("a line longer than {} bytes", protocol::MAX_LINE)),
            Line::End => Message::Closed(exit_status(pid)),
        };
        let last = !matches!(message, Message::Event(_));
        if sender.send(message).is_err() {
            return;
        }
        if let Some(wake) = &wake {
            wake();
        }
        if last {
            return;
        }
    }
}

/// refid: 282
fn reap(mut child: Child, grace: Duration) {
    let reaper = move || {
        let start = Instant::now();
        while start.elapsed() < grace {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
    };
    let _ = std::thread::Builder::new().name("video reaper".into()).spawn(reaper);
}

impl Video {
    /// refid: 223
    pub fn start(path: &Path, options: Options) -> Result<Video, Error> {
        let (max_width, max_height) = (options.max_width, options.max_height);
        check_size(options.width, options.height, max_width, max_height)?;
        let helper = match options.helper {
            Some(helper) => helper,
            None => default_helper()?,
        };
        // refid: 283
        let helper = std::path::absolute(&helper).map_err(|_| Error::HelperMissing(helper.clone()))?;
        if !helper.is_file() {
            return Err(Error::HelperMissing(helper));
        }
        // refid: 284
        if !std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
            return Err(Error::NotAFile(path.to_path_buf()));
        }
        let too_large = || Error::SharedMemory(format!("frames of {max_width} x {max_height} do not fit in memory"));
        let slot_bytes = protocol::slot_bytes(max_width, max_height).ok_or_else(too_large)?;
        let length = slot_bytes.checked_mul(SLOTS).ok_or_else(too_large)?;
        let memory = shm::create(length).map_err(|error| Error::SharedMemory(error.to_string()))?;
        let mapping = Mapping::new(memory.as_raw_fd(), length, false).map_err(|error| Error::SharedMemory(error.to_string()))?;
        let (command_input, command_output) = shm::command_pipe().map_err(|error| Error::Start(error.to_string()))?;

        let memory_fd = memory.as_raw_fd();
        let command_fd = command_input.as_raw_fd();
        let mut command = std::process::Command::new(&helper);
        command
            .arg("--shm-fd")
            .arg(memory_fd.to_string())
            .arg("--command-fd")
            .arg(command_fd.to_string())
            .arg("--slots")
            .arg(SLOTS.to_string())
            .arg("--slot-bytes")
            .arg(slot_bytes.to_string())
            .arg("--size")
            .arg(format!("{}x{}", options.width, options.height));
        if let Some(output) = &options.audio_output {
            command.arg("--ao").arg(output);
        }
        if let Some(library) = &options.libmpv {
            command.arg("--libmpv").arg(library);
        }
        if let Some(threads) = options.decoder_threads {
            command.arg("--threads").arg(threads.to_string());
        }
        if let Some(block) = options.block_for_target_time {
            command.arg("--block").arg(if block { "yes" } else { "no" });
        }
        // refid: 224
        command.arg("--").arg(std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        unsafe {
            command.pre_exec(move || {
                shm::keep_open_on_exec(memory_fd)?;
                shm::keep_open_on_exec(command_fd)
            })
        };
        let mut child = command.spawn().map_err(|error| Error::Start(format!("{}: {error}", helper.display())))?;
        drop(memory);
        drop(command_input);

        let Some(output) = child.stdout.take() else {
            reap(child, Duration::ZERO);
            return Err(Error::Start("no pipe from the video player".into()));
        };
        let (sender, inbox) = mpsc::sync_channel(EVENT_QUEUE);
        let wake = options.wake;
        let pid = child.id();
        if let Err(error) = std::thread::Builder::new().name("video events".into()).spawn(move || read_events(output, pid, sender, wake)) {
            reap(child, Duration::ZERO);
            return Err(Error::Start(error.to_string()));
        }
        let link = Link { commands: Mutex::new(Some(File::from(command_output))), held: Mutex::new([false; SLOTS]), stuck: AtomicBool::new(false) };
        Ok(Video {
            link: Arc::new(link),
            child: Some(child),
            inbox,
            mapping,
            slot_bytes,
            max_width,
            max_height,
            requested: vec![(options.width, options.height)],
            failure: None,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }

    /// refid: 225
    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<Event>, Error> {
        self.check()?;
        let message = match self.inbox.recv_timeout(timeout) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => Message::Closed(None),
        };
        let event = match message {
            Message::Event(event) => event,
            Message::Unknown(line) => return Err(self.fail(Error::Protocol(line))),
            Message::Closed(status) => {
                let status = status.unwrap_or_else(|| "its output ended while it still ran".into());
                return Err(self.fail(Error::Ended(status)));
            }
        };
        Ok(Some(match event {
            protocol::Event::Frame { slot, width, height, stride, time } => match self.accept(slot, width, height, stride) {
                true => Event::Frame(Frame { link: self.link.clone(), slot, width, height, stride: stride / protocol::PIXEL_BYTES, time }),
                false => {
                    let line = protocol::Event::Frame { slot, width, height, stride, time }.line();
                    return Err(self.fail(Error::Protocol(line.trim_end().to_string())));
                }
            },
            protocol::Event::VideoSize { width, height } => Event::VideoSize { width, height },
            protocol::Event::Rotation(degrees) => Event::Rotation(degrees),
            protocol::Event::Duration(seconds) => Event::Duration(seconds),
            protocol::Event::Position(seconds) => Event::Position(seconds),
            protocol::Event::Paused(paused) => Event::Paused(paused),
            protocol::Event::EndOfFile => Event::EndOfFile,
            protocol::Event::Stats(stats) => Event::Stats(stats),
            protocol::Event::Error(text) => return Err(self.fail(Error::Helper(text))),
        }))
    }

    /// refid: 285
    fn accept(&mut self, slot: usize, width: u32, height: u32, stride: usize) -> bool {
        let Some(asked) = self.requested.iter().position(|&size| size == (width, height)) else { return false };
        if slot >= SLOTS || stride != protocol::stride_bytes(width) || stride * height as usize > self.slot_bytes {
            return false;
        }
        let mut held = self.link.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if held[slot] {
            return false;
        }
        held[slot] = true;
        self.requested.drain(..asked);
        true
    }

    /// refid: 226
    pub fn pixels(&self, frame: &Frame) -> &[u32] {
        assert!(Arc::ptr_eq(&frame.link, &self.link), "frame of another video");
        let start = frame.slot * self.slot_bytes;
        let length = frame.stride * frame.height as usize;
        unsafe { std::slice::from_raw_parts(self.mapping.as_ptr().add(start).cast::<u32>(), length) }
    }

    /// refid: 227
    pub fn release(&mut self, frame: Frame) -> Result<(), Error> {
        assert!(Arc::ptr_eq(&frame.link, &self.link), "frame of another video");
        drop(frame);
        self.check()
    }

    pub fn set_size(&mut self, width: u32, height: u32) -> Result<(), Error> {
        check_size(width, height, self.max_width, self.max_height)?;
        self.send(protocol::Command::Size { width, height })?;
        if self.requested.last() != Some(&(width, height)) {
            if self.requested.len() == REQUESTED_SIZES {
                self.requested.remove(0);
            }
            self.requested.push((width, height));
        }
        Ok(())
    }

    pub fn play(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::Play)
    }

    pub fn pause(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::Pause)
    }

    /// refid: 228
    pub fn seek(&mut self, seconds: f64, mode: Seek) -> Result<(), Error> {
        if !seconds.is_finite() {
            return Err(Error::InvalidValue(format!("Cannot seek by {seconds} seconds")));
        }
        self.send(protocol::Command::Seek { seconds, mode })
    }

    /// refid: 229
    pub fn step_forward(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::StepForward)
    }

    /// refid: 230
    pub fn step_back(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::StepBack)
    }

    pub fn set_volume(&mut self, percent: f64) -> Result<(), Error> {
        if !(percent.is_finite() && percent >= 0.0) {
            return Err(Error::InvalidValue(format!("Cannot set the volume to {percent} %")));
        }
        self.send(protocol::Command::Volume(percent))
    }

    pub fn set_mute(&mut self, mute: bool) -> Result<(), Error> {
        self.send(protocol::Command::Mute(mute))
    }

    /// refid: 231
    pub fn request_stats(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::Stats)
    }

    fn send(&mut self, command: protocol::Command) -> Result<(), Error> {
        self.check()?;
        if self.link.send(&command) {
            return Ok(());
        }
        self.check()?;
        Err(self.fail(Error::Ended("it reads no more commands".into())))
    }

    /// refid: 286
    fn check(&mut self) -> Result<(), Error> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        if self.link.stuck.load(Ordering::Relaxed) {
            return Err(self.fail(Error::NotResponding));
        }
        Ok(())
    }

    /// refid: 287
    fn fail(&mut self, error: Error) -> Error {
        self.failure = Some(error.clone());
        if let Some(child) = self.child.take() {
            reap(child, Duration::ZERO);
        }
        error
    }
}

fn check_size(width: u32, height: u32, max_width: u32, max_height: u32) -> Result<(), Error> {
    if width == 0 || height == 0 {
        return Err(Error::EmptySize { width, height });
    }
    if width > max_width || height > max_height {
        return Err(Error::SizeTooLarge { width, height, max_width, max_height });
    }
    Ok(())
}

impl Drop for Video {
    /// refid: 232
    fn drop(&mut self) {
        self.link.send(&protocol::Command::Quit);
        self.link.commands.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(child) = self.child.take() {
            reap(child, QUIT_WAIT);
        }
    }
}
