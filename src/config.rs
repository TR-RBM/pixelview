use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::loader::SortBy;

pub const PANEL_WIDTH: u32 = 236;
pub const INTERVAL_DEFAULT_MS: u64 = 5000;
pub const INTERVAL_MIN_MS: u64 = 100;
pub const VOLUME_MAX: u32 = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    #[default]
    Black,
    Gray,
    White,
    Checkerboard,
}

impl Background {
    pub fn label(self) -> &'static str {
        match self {
            Background::Black => "Black",
            Background::Gray => "Gray",
            Background::White => "White",
            Background::Checkerboard => "Checkerboard",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Title {
    #[default]
    FileName,
    Path,
    ProgramName,
}

impl Title {
    pub const ALL: [Title; 3] = [Title::FileName, Title::Path, Title::ProgramName];

    pub fn label(self) -> &'static str {
        match self {
            Title::FileName => "File Name",
            Title::Path => "Path",
            Title::ProgramName => "Program Name",
        }
    }

    pub fn text(self, file: Option<&std::path::Path>) -> String {
        let shown = match self {
            Title::FileName => file.and_then(|file| file.file_name()).map(|name| name.to_string_lossy().into_owned()),
            Title::Path => file.map(|file| file.to_string_lossy().into_owned()),
            Title::ProgramName => None,
        };
        shown.unwrap_or_else(|| "pixelview".to_string())
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub fullscreen: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub always_on_top: bool,
    pub panel_width: u32,
    pub background: Background,
    pub title: Title,
}

impl Default for WindowState {
    fn default() -> Self {
        WindowState {
            fullscreen: true,
            x: None,
            y: None,
            width: None,
            height: None,
            always_on_top: false,
            panel_width: PANEL_WIDTH,
            background: Background::Black,
            title: Title::FileName,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Slideshow {
    pub interval_ms: u64,
    pub shuffle: bool,
    pub repeat: bool,
}

impl Default for Slideshow {
    fn default() -> Self {
        Slideshow { interval_ms: INTERVAL_DEFAULT_MS, shuffle: false, repeat: false }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Sound {
    pub volume: u32,
    pub mute: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Sound { volume: VOLUME_MAX, mute: false }
    }
}

/// refid: 336
impl<'de> Deserialize<'de> for Sound {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Sound, D::Error> {
        let value = toml::Value::deserialize(deserializer)?;
        let default = Sound::default();
        let volume = value.get("volume").and_then(toml::Value::as_integer).and_then(|volume| u32::try_from(volume).ok());
        let mute = value.get("mute").and_then(toml::Value::as_bool);
        Ok(Sound { volume: volume.map_or(default.volume, |volume| volume.min(VOLUME_MAX)), mute: mute.unwrap_or(default.mute) })
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub sort_by: SortBy,
    pub window: WindowState,
    pub slideshow: Slideshow,
    pub sound: Sound,
}

pub fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(folder) if !folder.is_empty() => PathBuf::from(folder),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("pixelview").join("config.toml"))
}

impl Config {
    pub fn load() -> Config {
        let mut config: Config = path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|content| toml::from_str(&content).ok())
            .unwrap_or_default();
        config.slideshow.interval_ms = config.slideshow.interval_ms.max(INTERVAL_MIN_MS);
        config.window.panel_width = config.window.panel_width.max(PANEL_WIDTH);
        config.sound.volume = config.sound.volume.min(VOLUME_MAX);
        config
    }

    pub fn store(&self) -> Result<(), String> {
        let path = path().ok_or("HOME is not set")?;
        let folder = path.parent().ok_or("Config path has no folder")?;
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        let content = toml::to_string(self).map_err(|error| error.to_string())?;
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, content).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, &path).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let config = Config::default();
        assert!(config.window.fullscreen);
        assert_eq!(config.slideshow.interval_ms, 5000);
        assert_eq!(config.sort_by, SortBy::Name);
        assert_eq!(config.window.background, Background::Black);
        assert_eq!(config.window.title, Title::FileName);
        assert_eq!(config.sound, Sound { volume: 100, mute: false });
    }

    #[test]
    fn title_texts() {
        let file = std::path::Path::new("/pictures/holiday/beach.png");
        assert_eq!(Title::FileName.text(Some(file)), "beach.png");
        assert_eq!(Title::Path.text(Some(file)), "/pictures/holiday/beach.png");
        assert_eq!(Title::ProgramName.text(Some(file)), "pixelview");
        for title in Title::ALL {
            assert_eq!(title.text(None), "pixelview");
        }
    }

    #[test]
    fn round_trip() {
        let mut config = Config::default();
        config.sort_by = SortBy::DateModified;
        config.window.fullscreen = false;
        config.window.x = Some(-20);
        config.window.width = Some(900);
        config.window.background = Background::Checkerboard;
        config.window.title = Title::Path;
        config.slideshow.interval_ms = 3_723_004;
        config.sound = Sound { volume: 35, mute: true };
        let content = toml::to_string(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&content).unwrap(), config);
    }

    #[test]
    fn a_wrong_sound_value_falls_back_by_itself() {
        for sound in ["volume = -1", "volume = \"loud\"", "volume = 1.5", "volume = 4294967296", "mute = 3", "volume = []"] {
            let text = format!("sort_by = \"size\"\n[slideshow]\ninterval_ms = 7000\n[sound]\n{sound}\n");
            let config: Config = toml::from_str(&text).unwrap_or_else(|error| panic!("{sound}: {error}"));
            assert_eq!(config.sort_by, SortBy::Size, "{sound}");
            assert_eq!(config.slideshow.interval_ms, 7000, "{sound}");
            assert_eq!(config.sound, Sound::default(), "{sound}");
        }
        let config: Config = toml::from_str("sort_by = \"size\"\nsound = 5\n").unwrap();
        assert_eq!((config.sort_by, config.sound), (SortBy::Size, Sound::default()));
        let config: Config = toml::from_str("[sound]\nvolume = 40\nmute = \"yes\"\n").unwrap();
        assert_eq!(config.sound, Sound { volume: 40, mute: false });
        let config: Config = toml::from_str("[sound]\nvolume = 150\nmute = true\n").unwrap();
        assert_eq!(config.sound, Sound { volume: 100, mute: true });
    }

    #[test]
    fn partial_file_takes_defaults() {
        let config: Config = toml::from_str("[slideshow]\nshuffle = true\n").unwrap();
        assert!(config.slideshow.shuffle);
        assert!(config.window.fullscreen);
        assert_eq!(config.slideshow.interval_ms, 5000);
        assert_eq!(config.sound.volume, 100);
    }
}
