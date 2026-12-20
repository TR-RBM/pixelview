//! Turns the icon files in assets/icons into pixel tables, so that the program holds the icons
//! as data and decodes no file when it runs, and writes the version of the build into
//! PIXELVIEW_VERSION.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const ICON_SIZE: u32 = 16;

/// The files in the order of `IconId` in src/icons.rs.
const NAMES: [&str; 37] = [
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
    "volume",
    "play",
    "pause",
    "mute_off",
    "mute_on",
];

/// The files of the package that the program is built from; a change to one of them can make the
/// checkout differ from its commit.
const INPUTS: [&str; 5] = ["src", "assets", "build.rs", "Cargo.toml", "Cargo.lock"];

/// Runs git in `folder` and returns what it printed, or None if git is missing or failed. Git takes
/// no optional lock, so that it does not write the index of the checkout while it is built.
fn git(folder: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("-C").arg(folder).args(arguments).env("GIT_OPTIONAL_LOCKS", "0").output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Sets PIXELVIEW_VERSION to the abbreviated commit the program is built from, followed by -dirty
/// when tracked files differ from it, or to the version in Cargo.toml outside a git checkout of
/// pixelview (a source archive, or a folder inside another repository).
fn version() {
    let package = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let canonical = |path: &Path| path.canonicalize().ok();
    let checkout = git(&package, &["rev-parse", "--show-toplevel"]).is_some_and(|top| canonical(Path::new(&top)) == canonical(&package));
    let commit = if checkout { git(&package, &["describe", "--always", "--dirty", "--exclude=*"]) } else { None };
    let version = commit.unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION"));
    println!("cargo::rustc-env=PIXELVIEW_VERSION={version}");
    if !checkout {
        return;
    }
    // A commit, a checkout, an amend or a reset moves HEAD or the branch it names; a commit or a
    // staged file changes the index; an edit of an input changes whether the checkout is dirty.
    let mut watched = vec!["HEAD".to_string(), "index".into(), "logs/HEAD".into(), "packed-refs".into()];
    watched.extend(git(&package, &["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
        if let Some(path) = git(&package, &["rev-parse", "--git-path", &name]).map(|path| package.join(path)) && path.exists() {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }
    for input in INPUTS {
        println!("cargo::rerun-if-changed={input}");
    }
}

fn main() {
    version();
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
