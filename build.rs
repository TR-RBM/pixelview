//! Turns the icon files in assets/icons into pixel tables, so that the program holds the icons
//! as data and decodes no file when it runs.

use std::fmt::Write;
use std::path::Path;

const ICON_SIZE: u32 = 16;

/// The files in the order of `IconId` in src/icons.rs.
const NAMES: [&str; 38] = [
    "options",
    "actions",
    "sort_by",
    "window_title",
    "brightness",
    "contrast",
    "effects",
    "interval",
    "transparency",
    "always_on_top_off",
    "always_on_top_on",
    "slideshow_off",
    "slideshow_on",
    "shuffle_off",
    "shuffle_on",
    "repeat_off",
    "repeat_on",
    "fullscreen_off",
    "fullscreen_on",
    "fit_to_window",
    "rotate_left",
    "rotate_right",
    "save",
    "invert",
    "background_black",
    "background_gray",
    "background_white",
    "background_checkerboard",
    "arrow_up",
    "arrow_down",
    "drop_down",
    "playback",
    "position",
    "volume",
    "play",
    "pause",
    "mute_off",
    "mute_on",
];

fn main() {
    println!("cargo::rerun-if-changed=assets/icons");
    let mut code = format!("#[cfg(test)]\nconst NAMES: [&str; {}] = {NAMES:?};\n", NAMES.len());
    writeln!(code, "static ICONS: [IconPixels; {}] = [", NAMES.len()).unwrap();
    for name in NAMES {
        let path = format!("assets/icons/{name}.png");
        let image = match image::open(&path) {
            Ok(image) => image.into_rgba8(),
            Err(error) => panic!("{path}: {error}"),
        };
        if image.dimensions() != (ICON_SIZE, ICON_SIZE) {
            panic!("{path} is {} x {} pixels, not {ICON_SIZE} x {ICON_SIZE}", image.width(), image.height());
        }
        code.push_str("    [");
        for pixel in image.pixels() {
            let [red, green, blue, alpha] = pixel.0;
            write!(code, "0x{:08X},", u32::from_be_bytes([alpha, red, green, blue])).unwrap();
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out).join("icons.rs"), code).expect("write icons.rs");
}
