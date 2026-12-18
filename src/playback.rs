//! refid: 300

use std::path::Path;
use std::time::{Duration, Instant};

use crate::config::{Sound, VOLUME_MAX};
use crate::frame::Frame;
use crate::render::{Picture, Pixels};
use crate::video::{self, Error, Event, Options, Seek, Video};

/// refid: 301
pub const MAX_FRAME_SIDE: u32 = 4096;

/// refid: 302
const FIRST_SIZE: (u32, u32) = (2, 2);

/// refid: 303
const WANTED_SIZES: usize = 16;

/// refid: 304
const AUDIO_OUTPUT: &str = "PIXELVIEW_AUDIO_OUTPUT";

/// refid: 305
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shown {
    Fit(u32, u32),
    Scale(f64),
}

impl Shown {
    fn scale(self, native: (u32, u32), rotation: u32) -> f64 {
        let (across, down) = if rotation % 180 == 90 { (native.1, native.0) } else { native };
        match self {
            Shown::Fit(0, _) | Shown::Fit(_, 0) => 1.0,
            Shown::Fit(width, height) => (f64::from(width) / f64::from(across.max(1))).min(f64::from(height) / f64::from(down.max(1))),
            Shown::Scale(scale) => scale,
        }
    }
}

/// refid: 338
const TARGET_REACHED: f64 = 0.5;

/// refid: 362
const SEEK_PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Update {
    pub frame: bool,
    pub size: bool,
    pub state: bool,
}

pub struct Playback {
    video: Video,
    frame: Option<video::Frame>,
    native: Option<(u32, u32)>,
    rotation: u32,
    shown: Shown,
    wanted: Vec<(u32, u32)>,
    duration: Option<f64>,
    paused: bool,
    ended: bool,
    /// refid: 339
    target: Option<(f64, Instant)>,
    /// refid: 340
    resume: Option<(f64, bool)>,
    failure: Option<Error>,
}

/// refid: 306
pub fn frame_size(native: (u32, u32), scale: f64) -> (u32, u32) {
    let (width, height) = (f64::from(native.0.max(1)), f64::from(native.1.max(1)));
    let limit = f64::from(MAX_FRAME_SIDE);
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let scale = scale.min(1.0).min(limit / width).min(limit / height);
    let side = |length: f64| ((length * scale).round() as u32).clamp(1, MAX_FRAME_SIDE);
    (side(width), side(height))
}

impl Playback {
    /// refid: 307
    pub fn start(path: &Path, sound: &Sound, wake: Box<dyn Fn() + Send>) -> Result<Playback, Error> {
        let mut options = Options::new(FIRST_SIZE.0, FIRST_SIZE.1);
        options.max_width = MAX_FRAME_SIDE;
        options.max_height = MAX_FRAME_SIDE;
        options.audio_output = std::env::var(AUDIO_OUTPUT).ok().filter(|output| !output.is_empty());
        options.wake = Some(wake);
        let mut video = Video::start(path, options)?;
        video.set_volume(f64::from(sound.volume.min(VOLUME_MAX)))?;
        video.set_mute(sound.mute)?;
        Ok(Playback {
            video,
            frame: None,
            native: None,
            rotation: 0,
            shown: Shown::Fit(0, 0),
            wanted: Vec::new(),
            duration: None,
            paused: false,
            ended: false,
            target: None,
            resume: None,
            failure: None,
        })
    }

    /// refid: 341
    pub fn resume(&mut self, time: f64, paused: bool) -> Result<(), Error> {
        self.pause()?;
        self.resume = Some((time, paused));
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.video.pid()
    }

    /// refid: 308
    pub fn poll(&mut self) -> Result<Update, Error> {
        let mut update = Update::default();
        if self.failure.is_some() {
            return Ok(update);
        }
        loop {
            let event = match self.video.next_event(Duration::ZERO) {
                Ok(Some(event)) => event,
                Ok(None) => return Ok(update),
                Err(error) => {
                    self.failure = Some(error.clone());
                    self.ended = true;
                    return Err(error);
                }
            };
            match event {
                Event::Frame(frame) => {
                    if !self.wanted.contains(&(frame.width, frame.height)) {
                        continue;
                    }
                    if let Some((time, paused)) = self.resume.take() {
                        if (frame.time - time).abs() > 0.5 / 30.0 {
                            self.seek_to(time)?;
                            if !paused {
                                self.play()?;
                            }
                            continue;
                        }
                        if !paused {
                            self.play()?;
                        }
                    }
                    if self.target.is_some_and(|(target, _)| (frame.time - target).abs() < TARGET_REACHED) {
                        self.target = None;
                    }
                    self.frame = Some(frame);
                    update.frame = true;
                }
                Event::VideoSize { width, height } => {
                    self.native = Some((width, height));
                    self.wanted.clear();
                    update.size = true;
                    self.ask_size()?;
                }
                Event::Rotation(degrees) => {
                    self.rotation = degrees;
                    update.size = true;
                    self.ask_size()?;
                }
                Event::Duration(seconds) => {
                    self.duration = (seconds.is_finite() && seconds > 0.0).then_some(seconds);
                    update.state = true;
                }
                Event::Position(_) | Event::Stats(_) => {}
                Event::Paused(paused) => {
                    self.paused = paused;
                    update.state = true;
                }
                Event::EndOfFile => {
                    self.target = None;
                    self.ended = true;
                    self.paused = true;
                    update.state = true;
                }
            }
        }
    }

    fn command(&mut self, command: impl FnOnce(&mut Video) -> Result<(), Error>) -> Result<(), Error> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        command(&mut self.video).inspect_err(|error| {
            self.failure = Some(error.clone());
            self.ended = true;
        })
    }

    fn ask_size(&mut self) -> Result<(), Error> {
        let Some(native) = self.native else { return Ok(()) };
        let size = frame_size(native, self.shown.scale(native, self.rotation));
        if self.wanted.last() == Some(&size) {
            return Ok(());
        }
        if self.wanted.len() == WANTED_SIZES {
            self.wanted.remove(0);
        }
        self.wanted.push(size);
        self.command(|video| video.set_size(size.0, size.1))
    }

    /// refid: 309
    pub fn show(&mut self, shown: Shown) -> Result<(), Error> {
        self.shown = shown;
        if self.failure.is_some() {
            return Ok(());
        }
        self.ask_size()
    }

    /// refid: 310
    pub fn size(&self) -> Option<(u32, u32)> {
        self.native
    }

    /// refid: 342
    pub fn rotation(&self) -> u32 {
        self.rotation
    }

    pub fn has_frame(&self) -> bool {
        self.frame.is_some()
    }

    /// refid: 311
    pub fn picture(&self) -> Option<(Picture<'_>, f64)> {
        let frame = self.frame.as_ref()?;
        let native = self.native?;
        let pixels = Pixels::Words { data: self.video.pixels(frame), stride: frame.stride };
        let factor = f64::from(native.0) / f64::from(frame.width.max(1));
        Some((Picture { width: frame.width, height: frame.height, pixels }, factor))
    }

    /// refid: 312
    pub fn still(&self) -> Option<Frame> {
        let frame = self.frame.as_ref()?;
        let words = self.video.pixels(frame);
        let mut data = Vec::with_capacity(frame.width as usize * frame.height as usize * 3);
        for row in words.chunks(frame.stride).take(frame.height as usize) {
            for pixel in &row[..frame.width as usize] {
                data.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8]);
            }
        }
        Some(Frame { width: frame.width, height: frame.height, channels: 3, data, delay_ms: 0 })
    }

    /// refid: 313
    pub fn time(&self) -> f64 {
        self.frame.as_ref().map_or(0.0, |frame| frame.time)
    }

    /// refid: 348
    pub fn shown_time(&self) -> f64 {
        self.live_target().unwrap_or_else(|| self.time())
    }

    fn live_target(&self) -> Option<f64> {
        self.target.filter(|(_, sent)| sent.elapsed() < SEEK_PATIENCE).map(|(target, _)| target)
    }

    /// refid: 363
    pub fn seeking(&self) -> bool {
        self.live_target().is_some()
    }

    /// refid: 364
    pub fn seek_deadline(&self) -> Option<Instant> {
        self.target.map(|(_, sent)| sent + SEEK_PATIENCE).filter(|deadline| Instant::now() < *deadline)
    }

    pub fn duration(&self) -> Option<f64> {
        self.duration
    }

    pub fn playing(&self) -> bool {
        !self.paused && !self.ended
    }

    /// refid: 314
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// refid: 315
    pub fn play(&mut self) -> Result<(), Error> {
        if self.ended {
            self.seek_to(0.0)?;
        }
        self.command(Video::play)?;
        self.paused = false;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), Error> {
        self.command(Video::pause)?;
        self.paused = true;
        Ok(())
    }

    pub fn toggle(&mut self) -> Result<(), Error> {
        if self.playing() { self.pause() } else { self.play() }
    }

    pub fn step(&mut self, forward: bool) -> Result<(), Error> {
        if forward {
            self.command(Video::step_forward)?;
        } else {
            self.command(Video::step_back)?;
            self.ended = false;
        }
        self.target = None;
        self.paused = true;
        Ok(())
    }

    /// refid: 343
    pub fn seek_by(&mut self, seconds: f64) -> Result<(), Error> {
        self.seek_to(self.live_target().unwrap_or_else(|| self.time()) + seconds)
    }

    /// refid: 316
    pub fn seek_to(&mut self, seconds: f64) -> Result<(), Error> {
        let target = seconds.clamp(0.0, self.duration.unwrap_or(f64::INFINITY));
        self.command(|video| video.seek(target, Seek::Absolute))?;
        self.target = Some((target, Instant::now()));
        self.ended = self.duration.is_some_and(|duration| target >= duration);
        Ok(())
    }

    pub fn set_volume(&mut self, volume: u32) -> Result<(), Error> {
        self.command(|video| video.set_volume(f64::from(volume.min(VOLUME_MAX))))
    }

    pub fn set_mute(&mut self, mute: bool) -> Result<(), Error> {
        self.command(|video| video.set_mute(mute))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_never_larger_than_the_video_or_the_limit() {
        assert_eq!(frame_size((1920, 1080), 1.0), (1920, 1080));
        assert_eq!(frame_size((1920, 1080), 3.5), (1920, 1080));
        assert_eq!(frame_size((3840, 2160), 0.5), (1920, 1080));
        assert_eq!(frame_size((1920, 1080), 800.0 / 1920.0), (800, 450));
        assert_eq!(frame_size((7680, 4320), 1.0), (4096, 2304));
        assert_eq!(frame_size((2160, 3840), 1.0), (2160, 3840));
        assert_eq!(frame_size((1920, 1080), 0.0001), (1, 1));
        assert_eq!(frame_size((1920, 1080), f64::NAN), (1920, 1080));
        assert_eq!(frame_size((0, 0), 1.0), (1, 1));
        assert_eq!(Shown::Fit(960, 1080).scale((1920, 1080), 0), 0.5);
        assert_eq!(Shown::Fit(0, 0).scale((1920, 1080), 0), 1.0);
        assert_eq!(Shown::Scale(0.25).scale((1920, 1080), 0), 0.25);
        assert_eq!(Shown::Fit(1920, 1080).scale((640, 360), 180), 3.0);
        assert_eq!(Shown::Fit(1920, 1080).scale((640, 360), 90), 1080.0 / 640.0);
        assert_eq!(Shown::Fit(1920, 1080).scale((1920, 1080), 270), 0.5625);
    }
}
