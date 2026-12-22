# pixelview

![Rust edition 2024](https://img.shields.io/badge/Rust-edition%202024-orange?logo=rust)
![Last commit](https://img.shields.io/github/last-commit/TR-RBM/pixelview)
![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-blue)

pixelview is an image and video viewer for Linux. It draws on the CPU and opens JPEG, PNG, GIF, WebP, BMP, TIFF, AVIF, ICO and SVG files. With libmpv installed, it also plays MP4, MKV, WebM, MOV, AVI, MPEG, OGV, WMV and FLV videos.

![pixelview shows a picture in fullscreen mode, with the settings panel at the top right](assets/screenshot.png)

## Install

The build needs Rust and the library dav1d (Arch Linux: `pacman -S dav1d`). Videos need libmpv at run time (Arch Linux: `pacman -S mpv`). These commands build pixelview and its video helper, install both to `~/.local/bin` and add pixelview to the programs that file managers offer for images and videos.

```
cargo build --release
install -m 755 target/release/pixelview target/release/pixelview-video ~/.local/bin/
install -m 644 pixelview.desktop ~/.local/share/applications/pixelview.desktop
```

## Use

```
pixelview FILE
```

> [!WARNING]
> <kbd>Ctrl</kbd>+<kbd>S</kbd> overwrites the image file. pixelview keeps no copy of the old file.

| Key | Action |
|---|---|
| <kbd>Right Arrow</kbd>, <kbd>D</kbd>, <kbd>W</kbd> | Show the next image or video of the folder |
| <kbd>Left Arrow</kbd>, <kbd>A</kbd>, <kbd>S</kbd> | Show the previous image or video of the folder |
| Mouse wheel, <kbd>+</kbd>, <kbd>-</kbd> | Zoom in or out |
| Drag with the left mouse button | Move the image |
| Click or drag on the time bar | Jump to a place in a video |
| <kbd>C</kbd> | Fit the image to the window |
| <kbd>R</kbd> | Rotate the image to the right |
| <kbd>Shift</kbd>+<kbd>R</kbd> | Rotate the image to the left |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Save rotation, adjustments and effects to the file |
| <kbd>Delete</kbd> | Move the image or video to the trash and show the next one |
| <kbd>F5</kbd> | Start or stop the slideshow |
| <kbd>Space</kbd> | Pause or continue the slideshow, an animation or a video |
| <kbd>,</kbd> | Show the previous frame of an animation or a video |
| <kbd>.</kbd> | Show the next frame of an animation or a video |
| <kbd>Shift</kbd>+<kbd>Left Arrow</kbd>, <kbd>Shift</kbd>+<kbd>Right Arrow</kbd> | Jump 5 seconds back or forward in a video |
| <kbd>Up Arrow</kbd>, <kbd>Down Arrow</kbd> | Turn the sound of a video up or down |
| <kbd>M</kbd> | Mute the sound of a video or turn it on again |
| <kbd>F11</kbd> | Switch fullscreen mode on or off |
| <kbd>H</kbd> | Show or hide the keyboard shortcuts |
| <kbd>Escape</kbd> | Quit |

> [!NOTE]
> <kbd>Delete</kbd> works only if Thunar and gio are installed. Thunar lists the trash and restores a file from it.

## Settings

Move the mouse pointer to show the settings panel. The panel hides after 2 seconds without a movement, unless the pointer is on it. At its top, the panel shows the name pixelview and the version: the commit pixelview was built from, with `-dirty` if the files differed from it. `pixelview --version` prints the same. A build outside a git checkout shows the version in `Cargo.toml` instead. While a video is shown, the panel continues with the section Video (play and pause, the volume), and a time bar with play and pause shows at the bottom of the window with it. While you drag the time bar, the video pauses and shows the place under the pointer.

pixelview stores the settings and the window state in `$XDG_CONFIG_HOME/pixelview/config.toml` (default `~/.config/pixelview/config.toml`).

## Icons

![The 37 icons of the settings panel](assets/icons-overview.png)

The icons of the settings panel are the PNG files in `assets/icons`, each 16 x 16 pixels. To change an icon, edit its file and build pixelview again.

## Test

> [!CAUTION]
> The scripts `check_view.py`, `input_test.py`, `measure.py` and `video_test.py` move the mouse pointer and press keys on the X display they are given. Give them a test display, not the desktop you work on.

<details>
<summary>Run the unit tests and the tests with simulated input</summary>

The tests need Python 3 with Pillow and numpy, ImageMagick, libavif (avifenc, avifdec), exiv2 and xdotool. The first command draws the test images, the second command runs the unit tests.

```
python3 tests/make_images.py
cargo test
```

Start a test display with a window manager, for example awesome:

```
Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp &
DISPLAY=:99 awesome -c /etc/xdg/awesome/rc.lua &
```

Then run the scripts with the program and the display:

```
python3 tests/check_view.py target/release/pixelview :99
python3 tests/input_test.py target/release/pixelview :99
python3 tests/measure.py target/release/pixelview :99
```

The video tests need ffmpeg and libmpv. They play the test videos without sound:

```
tests/make_videos.sh
cargo build --release
cargo test --release video:: -- --ignored --test-threads=1
python3 tests/video_test.py target/release/pixelview :99
```

</details>

## Comments

The comments of the source files are in `docs/`. [codecleaner](https://github.com/TR-RBM/codecleaner) moved them there and left a `refid` in the code. This command puts them back into the code:

```
codecleanup --in=src/ --docs=docs/ --restore
```

## License

pixelview is licensed under the Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).

pixelview draws its texts in the font Mononoki, which is licensed under the SIL Open Font License 1.1, see [LICENSE-mononoki.txt](assets/fonts/LICENSE-mononoki.txt).
