//! refid: 208
// refid: 209
#![allow(dead_code)]

pub mod protocol;
pub mod shm;
#[cfg(test)]
mod tests;

use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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

/// refid: 219
#[derive(Debug)]
pub struct Frame {
    owner: u64,
    slot: usize,
    pub width: u32,
    pub height: u32,
    /// refid: 220
    pub stride: usize,
    /// refid: 221
    pub time: f64,
}

#[derive(Debug)]
pub enum Event {
    Frame(Frame),
    VideoSize { width: u32, height: u32 },
    Duration(f64),
    Position(f64),
    Paused(bool),
    EndOfFile,
    Stats(Stats),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    HelperMissing(PathBuf),
    Start(String),
    SharedMemory(String),
    SizeTooLarge { width: u32, height: u32, max_width: u32, max_height: u32 },
    /// refid: 222
    Helper(String),
    Ended(String),
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::HelperMissing(path) => write!(formatter, "The video player {} was not found", path.display()),
            Error::Start(reason) => write!(formatter, "The video player could not be started: {reason}"),
            Error::SharedMemory(reason) => write!(formatter, "Memory for video frames could not be set up: {reason}"),
            Error::SizeTooLarge { width, height, max_width, max_height } => {
                write!(formatter, "Video size {width} x {height} is larger than the {max_width} x {max_height} set up")
            }
            Error::Helper(text) => formatter.write_str(text),
            Error::Ended(status) => write!(formatter, "The video player ended unexpectedly ({status})"),
            Error::Protocol(line) => write!(formatter, "The video player sent an unknown message: {line}"),
        }
    }
}

enum Message {
    Event(protocol::Event),
    Unknown(String),
    Closed,
}

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

pub struct Video {
    owner: u64,
    child: Option<Child>,
    commands: ChildStdin,
    inbox: Receiver<Message>,
    mapping: Mapping,
    slot_bytes: usize,
    max_width: u32,
    max_height: u32,
    failure: Option<Error>,
}

fn default_helper() -> PathBuf {
    let program = std::env::current_exe().unwrap_or_default();
    program.with_file_name(HELPER)
}

fn read_events(output: ChildStdout, sender: Sender<Message>, wake: Option<Box<dyn Fn() + Send>>) {
    let mut lines = BufReader::new(output);
    let mut line = String::new();
    loop {
        line.clear();
        let message = match lines.read_line(&mut line) {
            Ok(0) | Err(_) => Message::Closed,
            Ok(_) => match protocol::Event::parse(&line) {
                Some(event) => Message::Event(event),
                None => Message::Unknown(line.trim_end().to_string()),
            },
        };
        let closed = matches!(message, Message::Closed);
        if sender.send(message).is_err() {
            return;
        }
        if let Some(wake) = &wake {
            wake();
        }
        if closed {
            return;
        }
    }
}

fn wait_until(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(2)),
            _ => return None,
        }
    }
}

impl Video {
    /// refid: 223
    pub fn start(path: &Path, options: Options) -> Result<Video, Error> {
        let helper = options.helper.unwrap_or_else(default_helper);
        if !helper.is_file() {
            return Err(Error::HelperMissing(helper));
        }
        let (max_width, max_height) = (options.max_width, options.max_height);
        if options.width > max_width || options.height > max_height || options.width == 0 || options.height == 0 {
            return Err(Error::SizeTooLarge { width: options.width, height: options.height, max_width, max_height });
        }
        let slot_bytes = protocol::slot_bytes(max_width, max_height);
        let length = slot_bytes * SLOTS;
        let memory = shm::create(length).map_err(|error| Error::SharedMemory(error.to_string()))?;
        let mapping = Mapping::new(memory.as_raw_fd(), length, false).map_err(|error| Error::SharedMemory(error.to_string()))?;

        let fd = memory.as_raw_fd();
        let mut command = std::process::Command::new(&helper);
        command
            .arg("--shm-fd")
            .arg(fd.to_string())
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
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        unsafe { command.pre_exec(move || shm::keep_open_on_exec(fd)) };
        let mut child = command.spawn().map_err(|error| Error::Start(error.to_string()))?;
        drop(memory);

        let (Some(commands), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Start("no pipe to the video player".into()));
        };
        let (sender, inbox) = mpsc::channel();
        let wake = options.wake;
        if let Err(error) = std::thread::Builder::new().name("video events".into()).spawn(move || read_events(output, sender, wake)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Start(error.to_string()));
        }
        Ok(Video {
            owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            child: Some(child),
            commands,
            inbox,
            mapping,
            slot_bytes,
            max_width,
            max_height,
            failure: None,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }

    /// refid: 225
    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<Event>, Error> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        let message = match self.inbox.recv_timeout(timeout) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => Message::Closed,
        };
        let event = match message {
            Message::Event(event) => event,
            Message::Unknown(line) => return Err(self.fail(Error::Protocol(line))),
            Message::Closed => {
                let ended = Error::Ended(self.exit_status());
                return Err(self.fail(ended));
            }
        };
        Ok(Some(match event {
            protocol::Event::Frame { slot, width, height, stride, time } => {
                let bytes = stride.checked_mul(height as usize);
                let fits = slot < SLOTS
                    && stride % protocol::PIXEL_BYTES == 0
                    && width as usize * protocol::PIXEL_BYTES <= stride
                    && bytes.is_some_and(|bytes| bytes <= self.slot_bytes);
                if !fits {
                    let line = protocol::Event::Frame { slot, width, height, stride, time }.line();
                    return Err(self.fail(Error::Protocol(line.trim_end().to_string())));
                }
                Event::Frame(Frame { owner: self.owner, slot, width, height, stride: stride / protocol::PIXEL_BYTES, time })
            }
            protocol::Event::VideoSize { width, height } => Event::VideoSize { width, height },
            protocol::Event::Duration(seconds) => Event::Duration(seconds),
            protocol::Event::Position(seconds) => Event::Position(seconds),
            protocol::Event::Paused(paused) => Event::Paused(paused),
            protocol::Event::EndOfFile => Event::EndOfFile,
            protocol::Event::Stats(stats) => Event::Stats(stats),
            protocol::Event::Error(text) => return Err(self.fail(Error::Helper(text))),
        }))
    }

    /// refid: 226
    pub fn pixels(&self, frame: &Frame) -> &[u32] {
        assert_eq!(frame.owner, self.owner, "frame of another video");
        let start = frame.slot * self.slot_bytes;
        let length = frame.stride * frame.height as usize;
        unsafe { std::slice::from_raw_parts(self.mapping.as_ptr().add(start).cast::<u32>(), length) }
    }

    /// refid: 227
    pub fn release(&mut self, frame: Frame) -> Result<(), Error> {
        assert_eq!(frame.owner, self.owner, "frame of another video");
        self.send(protocol::Command::Release(frame.slot))
    }

    pub fn set_size(&mut self, width: u32, height: u32) -> Result<(), Error> {
        let (max_width, max_height) = (self.max_width, self.max_height);
        if width > max_width || height > max_height || width == 0 || height == 0 {
            return Err(Error::SizeTooLarge { width, height, max_width, max_height });
        }
        self.send(protocol::Command::Size { width, height })
    }

    pub fn play(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::Play)
    }

    pub fn pause(&mut self) -> Result<(), Error> {
        self.send(protocol::Command::Pause)
    }

    /// refid: 228
    pub fn seek(&mut self, seconds: f64, mode: Seek) -> Result<(), Error> {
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
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        if self.commands.write_all(command.line().as_bytes()).is_err() {
            let ended = Error::Ended(self.exit_status());
            return Err(self.fail(ended));
        }
        Ok(())
    }

    fn fail(&mut self, error: Error) -> Error {
        self.failure = Some(error.clone());
        error
    }

    fn exit_status(&mut self) -> String {
        let Some(child) = self.child.as_mut() else { return "already ended".into() };
        match wait_until(child, EXIT_WAIT) {
            Some(status) => {
                self.child = None;
                status.to_string()
            }
            None => "its output ended, it still runs".into(),
        }
    }
}

impl Drop for Video {
    /// refid: 232
    fn drop(&mut self) {
        let _ = self.commands.write_all(protocol::Command::Quit.line().as_bytes());
        if let Some(mut child) = self.child.take() {
            let reaper = move || {
                if wait_until(&mut child, QUIT_WAIT).is_none() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            };
            let _ = std::thread::Builder::new().name("video reaper".into()).spawn(reaper);
        }
    }
}
