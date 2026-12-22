mod app;
mod avif;
mod avif_boxes;
mod avif_yuv;
mod config;
mod frame;
mod icons;
mod loader;
mod orient;
mod playback;
mod render;
mod save;
mod startup;
mod svg;
mod save_avif;
mod save_exif;
mod save_gif;
mod save_jpeg;
mod save_png;
mod save_tiff;
mod save_webp;
mod text;
mod timing;
mod tone;
mod trash;
mod ui;
mod video;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use winit::event_loop::EventLoop;

use app::{App, Outbox};
use config::Config;

/// The commit pixelview was built from, as build.rs found it.
const VERSION: &str = env!("PIXELVIEW_VERSION");

const USAGE: &str = "Usage: pixelview [OPTION] [FILE]

Options:
  --timing   Print the time of each drawn window to standard error
  --help     Show this help
  --version  Show the version";

fn main() {
    // refid: 66
    unsafe { std::env::set_var("XCOMPOSEFILE", "/dev/null") };

    let mut timing = false;
    let mut file: Option<PathBuf> = None;
    for argument in std::env::args_os().skip(1) {
        match argument.to_str() {
            Some("--timing") => timing = true,
            Some("--help") => return println!("{USAGE}"),
            Some("--version") => return println!("pixelview {VERSION}"),
            _ => file = Some(PathBuf::from(argument)),
        }
    }

    let (sender, inbox) = std::sync::mpsc::channel();
    let outbox = Outbox { sender, waker: Arc::new(OnceLock::new()) };
    let mut app = App::new(Config::load(), outbox.clone(), inbox, timing);
    if let Some(file) = file {
        let file = std::path::absolute(&file).unwrap_or(file);
        app.open(&file, false);
    }

    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("pixelview: {error}");
            std::process::exit(1);
        }
    };
    let _ = outbox.waker.set(event_loop.create_proxy());
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("pixelview: {error}");
        std::process::exit(1);
    }
}
