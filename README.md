# pixelview

pixelview is an image viewer for Linux. It draws on the CPU and opens JPEG, PNG, GIF, WebP, BMP, TIFF, AVIF and ICO files.

## Install

The build needs Rust and the library dav1d (Arch: `pacman -S dav1d`).

```
cargo build --release
install -m 755 target/release/pixelview ~/.local/bin/pixelview
install -m 644 pixelview.desktop ~/.local/share/applications/pixelview.desktop
```

## Use

```
pixelview FILE
```

| Key | Action |
|---|---|
| Right Arrow, D, W | Next image in the folder |
| Left Arrow, A, S | Previous image in the folder |
| Mouse wheel, +, - | Zoom |
| Drag with the left mouse button | Move the image |
| C | Fit to window |
| R, Shift+R | Rotate right or left |
| Ctrl+S | Save rotation, adjustments and effects to the file |
| F5 | Start or stop the slideshow |
| Space | Pause or continue the slideshow or an animation |
| , and . | Previous or next frame of an animation |
| Delete | Move the image to the trash and show the next image (needs Thunar and gio) |
| F11 | Fullscreen |
| H | Show or hide the keyboard shortcuts |
| Escape | Quit |

Move the mouse pointer to show the settings panel. It hides after 2 seconds without a movement, unless the pointer is on it.

Settings and the window state are stored in `$XDG_CONFIG_HOME/pixelview/config.toml` (default `~/.config/pixelview/config.toml`).

## Test

The tests need Python 3 with Pillow and numpy, ImageMagick, libavif (avifenc, avifdec), exiv2 and xdotool.

```
python3 tests/make_images.py
cargo test
```

These scripts start the viewer on an X display and control it with xdotool. Use a test display (Xvfb with a window manager), not the desktop you work on.

```
python3 tests/check_view.py target/release/pixelview :99
python3 tests/input_test.py target/release/pixelview :99
python3 tests/measure.py target/release/pixelview :99
```

## Comments

The comments of the source files are in `docs/`, moved there by [codecleaner](https://github.com/TR-RBM/codecleaner). `codecleanup --in=src/ --docs=docs/ --restore` puts them back into the code.

## Font

The texts are drawn in Mononoki (SIL Open Font License 1.1, see `assets/fonts/LICENSE-mononoki.txt`).
