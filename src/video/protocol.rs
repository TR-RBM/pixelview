//! refid: 181

/// refid: 182
pub const PAGE: usize = 4096;

/// refid: 183
pub const PIXEL_BYTES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seek {
    Absolute,
    Relative,
    /// refid: 356
    Keyframe,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Size { width: u32, height: u32 },
    Play,
    Pause,
    Seek { seconds: f64, mode: Seek },
    StepForward,
    StepBack,
    Volume(f64),
    Mute(bool),
    Release(usize),
    Stats,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub avsync: f64,
    pub dropped_by_output: u64,
    pub dropped_by_decoder: u64,
    pub delayed: u64,
    pub volume: f64,
    pub mute: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Frame { slot: usize, width: u32, height: u32, stride: usize, time: f64 },
    VideoSize { width: u32, height: u32 },
    /// refid: 344
    Rotation(u32),
    Duration(f64),
    /// refid: 184
    Position(f64),
    /// refid: 185
    Paused(bool),
    EndOfFile,
    Stats(Stats),
    /// refid: 186
    Error(String),
}

/// refid: 187
pub fn stride_bytes(width: u32) -> usize {
    (width as usize * PIXEL_BYTES).div_ceil(64) * 64
}

/// refid: 188
pub fn slot_bytes(max_width: u32, max_height: u32) -> Option<usize> {
    let bytes = stride_bytes(max_width).checked_mul(max_height as usize)?;
    bytes.div_ceil(PAGE).checked_mul(PAGE)
}

/// refid: 245
pub const MAX_LINE: usize = 4096;

/// refid: 246
pub const MAX_SIDE: u32 = 65536;

/// refid: 247
fn parse_time(word: &str) -> Option<f64> {
    let seconds: f64 = word.parse().ok()?;
    seconds.is_finite().then_some(seconds.max(0.0))
}

fn parse_side(word: &str) -> Option<u32> {
    word.parse().ok().filter(|side| (1..=MAX_SIDE).contains(side))
}

fn flag(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn parse_flag(word: &str) -> Option<bool> {
    match word {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

impl Command {
    pub fn line(&self) -> String {
        match self {
            Command::Size { width, height } => format!("size {width} {height}\n"),
            Command::Play => "play\n".into(),
            Command::Pause => "pause\n".into(),
            Command::Seek { seconds, mode: Seek::Absolute } => format!("seek {seconds} absolute\n"),
            Command::Seek { seconds, mode: Seek::Relative } => format!("seek {seconds} relative\n"),
            Command::Seek { seconds, mode: Seek::Keyframe } => format!("seek {seconds} keyframe\n"),
            Command::StepForward => "step forward\n".into(),
            Command::StepBack => "step back\n".into(),
            Command::Volume(percent) => format!("volume {percent}\n"),
            Command::Mute(on) => format!("mute {}\n", flag(*on)),
            Command::Release(slot) => format!("release {slot}\n"),
            Command::Stats => "stats\n".into(),
            Command::Quit => "quit\n".into(),
        }
    }

    pub fn parse(line: &str) -> Option<Command> {
        let words: Vec<&str> = line.split_whitespace().collect();
        Some(match words.as_slice() {
            ["size", width, height] => Command::Size { width: width.parse().ok()?, height: height.parse().ok()? },
            ["play"] => Command::Play,
            ["pause"] => Command::Pause,
            ["seek", seconds, "absolute"] => Command::Seek { seconds: seconds.parse().ok()?, mode: Seek::Absolute },
            ["seek", seconds, "relative"] => Command::Seek { seconds: seconds.parse().ok()?, mode: Seek::Relative },
            ["seek", seconds, "keyframe"] => Command::Seek { seconds: seconds.parse().ok()?, mode: Seek::Keyframe },
            ["step", "forward"] => Command::StepForward,
            ["step", "back"] => Command::StepBack,
            ["volume", percent] => Command::Volume(percent.parse().ok()?),
            ["mute", on] => Command::Mute(parse_flag(on)?),
            ["release", slot] => Command::Release(slot.parse().ok()?),
            ["stats"] => Command::Stats,
            ["quit"] => Command::Quit,
            _ => return None,
        })
    }
}

impl Event {
    pub fn line(&self) -> String {
        match self {
            Event::Frame { slot, width, height, stride, time } => format!("frame {slot} {width} {height} {stride} {time}\n"),
            Event::VideoSize { width, height } => format!("video_size {width} {height}\n"),
            Event::Rotation(degrees) => format!("rotation {degrees}\n"),
            Event::Duration(seconds) => format!("duration {seconds}\n"),
            Event::Position(seconds) => format!("position {seconds}\n"),
            Event::Paused(paused) => format!("paused {}\n", flag(*paused)),
            Event::EndOfFile => "eof\n".into(),
            Event::Stats(stats) => format!(
                "stats {} {} {} {} {} {}\n",
                stats.avsync,
                stats.dropped_by_output,
                stats.dropped_by_decoder,
                stats.delayed,
                stats.volume,
                flag(stats.mute)
            ),
            Event::Error(text) => {
                let mut text = text.replace('\n', " ");
                let mut end = MAX_LINE / 2;
                while !text.is_char_boundary(end.min(text.len())) {
                    end -= 1;
                }
                text.truncate(end);
                format!("error {text}\n")
            }
        }
    }

    pub fn parse(line: &str) -> Option<Event> {
        let line = line.trim_end_matches('\n');
        if let Some(text) = line.strip_prefix("error ") {
            return Some(Event::Error(text.to_string()));
        }
        let words: Vec<&str> = line.split(' ').collect();
        Some(match words.as_slice() {
            ["frame", slot, width, height, stride, time] => Event::Frame {
                slot: slot.parse().ok()?,
                width: parse_side(width)?,
                height: parse_side(height)?,
                stride: stride.parse().ok()?,
                time: parse_time(time)?,
            },
            ["video_size", width, height] => Event::VideoSize { width: parse_side(width)?, height: parse_side(height)? },
            ["rotation", degrees] => Event::Rotation(degrees.parse().ok().filter(|degrees| [0, 90, 180, 270].contains(degrees))?),
            ["duration", seconds] => Event::Duration(seconds.parse().ok().filter(|seconds: &f64| seconds.is_finite() && *seconds >= 0.0)?),
            ["position", seconds] => Event::Position(parse_time(seconds)?),
            ["paused", paused] => Event::Paused(parse_flag(paused)?),
            ["eof"] => Event::EndOfFile,
            ["stats", avsync, output, decoder, delayed, volume, mute] => Event::Stats(Stats {
                avsync: avsync.parse().ok()?,
                dropped_by_output: output.parse().ok()?,
                dropped_by_decoder: decoder.parse().ok()?,
                delayed: delayed.parse().ok()?,
                volume: volume.parse().ok()?,
                mute: parse_flag(mute)?,
            }),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_survive_their_line() {
        let commands = [
            Command::Size { width: 1920, height: 1080 },
            Command::Play,
            Command::Pause,
            Command::Seek { seconds: 5.25, mode: Seek::Absolute },
            Command::Seek { seconds: -2.0, mode: Seek::Relative },
            Command::Seek { seconds: 7.5, mode: Seek::Keyframe },
            Command::StepForward,
            Command::StepBack,
            Command::Volume(55.5),
            Command::Mute(true),
            Command::Mute(false),
            Command::Release(2),
            Command::Stats,
            Command::Quit,
        ];
        for command in commands {
            assert_eq!(Command::parse(&command.line()), Some(command.clone()), "{command:?}");
        }
        assert_eq!(Command::parse("seek 1 sideways"), None);
        assert_eq!(Command::parse("release -1"), None);
        assert_eq!(Command::parse(""), None);
    }

    #[test]
    fn events_survive_their_line() {
        let events = [
            Event::Frame { slot: 1, width: 1920, height: 1080, stride: 7680, time: 0.0333333 },
            Event::VideoSize { width: 3840, height: 2160 },
            Event::Rotation(270),
            Event::Duration(10.0),
            Event::Position(4.9666),
            Event::Paused(true),
            Event::EndOfFile,
            Event::Stats(Stats { avsync: -0.001, dropped_by_output: 1, dropped_by_decoder: 0, delayed: 2, volume: 80.0, mute: true }),
            Event::Error("The file could not be played: loading failed".into()),
        ];
        for event in events {
            assert_eq!(Event::parse(&event.line()), Some(event.clone()), "{event:?}");
        }
        assert_eq!(Event::parse(&Event::Error("two\nlines".into()).line()), Some(Event::Error("two lines".into())));
        assert!(Event::Error("é".repeat(5000)).line().len() <= MAX_LINE);
        assert_eq!(Event::parse("frame 1 2"), None);
        assert_eq!(Event::parse("rotation 45"), None);
        assert_eq!(Event::parse("rotation -90"), None);
    }

    #[test]
    fn slots_hold_whole_rows_and_pages() {
        assert_eq!(stride_bytes(1920), 7680);
        assert_eq!(stride_bytes(1), 64);
        assert_eq!(stride_bytes(17), 128);
        assert_eq!(slot_bytes(1920, 1080), Some(8_294_400));
        assert_eq!(slot_bytes(1, 1), Some(PAGE));
        assert_eq!(slot_bytes(u32::MAX, u32::MAX), None);
    }
}
