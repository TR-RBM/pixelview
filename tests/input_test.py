"""Controls pixelview with simulated input and measures the time from each input to the redrawn window.

Usage: python3 tests/input_test.py BINARY DISPLAY [--out FILE.tsv] [--shots DIR] [--refresh HZ]

The display must be a test display (Xvfb with a window manager), not a desktop someone works on.
The script copies the images it works on to a temporary folder, so that Save changes no test image.
The viewer gets its own data folder (XDG_DATA_HOME), so that Delete fills no trash but the one of the test.

Two times are written for each input: redraw_ms runs from the arrival of the event in the viewer to
the frame handed to the display server, end_to_end_ms from just before xdotool is started to the
same moment. An input is reported as slow when redraw_ms is longer than one frame at the refresh rate.
"""

import argparse
import csv
import os
import shutil
import sys
import tempfile
import time
import tomllib
from pathlib import Path

from PIL import Image, ImageChops

import drive

IMAGES = Path(__file__).resolve().parent / "images"
# Seconds of pointer rest after which the viewer hides the settings panel.
REST = 2.0
PHOTO = IMAGES / "large" / "photo-4000x3000.jpg"
SMALL = ("photo-320x240.png", "photo-240x320.jpg", "png-alpha.png", "gif-animated.gif", "webp-lossless.webp")


class Session:
    def __init__(self, options, work):
        self.options = options
        self.work = Path(work)
        self.folder = self.work / "images"
        self.folder.mkdir()
        shutil.copy(PHOTO, self.folder / "b-photo.jpg")
        for index, name in enumerate(SMALL):
            shutil.copy(IMAGES / name, self.folder / "{}-{}".format("acdef"[index], name))
        self.config_home = self.work / "config"
        self.problems = []
        self.steps = []
        self.viewer = None
        self.last_shot = None

    def start(self, arguments, config_text=None, keep_config=False, viewer_environment=None):
        """Starts the viewer with the given config.toml, with the stored one, or without one."""
        stored = self.config_home / "pixelview" / "config.toml"
        if config_text is not None:
            stored.parent.mkdir(parents=True, exist_ok=True)
            stored.write_text(config_text, encoding="utf-8")
        elif not keep_config and stored.exists():
            stored.unlink()
        self.collect_steps()
        environment = dict({"XDG_DATA_HOME": str(self.work / "data")}, **(viewer_environment or {}))
        self.viewer = drive.Viewer(self.options.binary, arguments, self.options.display, str(self.config_home),
                                   viewer_environment=environment)
        return self.viewer

    def collect_steps(self):
        """Keeps the measured inputs of the viewer that is replaced or closed."""
        if self.viewer:
            self.steps += self.viewer.steps
            self.viewer.steps = []

    def config(self):
        with open(self.config_home / "pixelview" / "config.toml", "rb") as source:
            return tomllib.load(source)

    def expect(self, condition, text):
        if not condition:
            self.problems.append(text)
            print("PROBLEM", text, flush=True)

    def shot(self, name):
        path = self.work / (name + ".png")
        self.viewer.screenshot(str(path))
        if self.options.shots:
            Path(self.options.shots).mkdir(parents=True, exist_ok=True)
            shutil.copy(path, Path(self.options.shots) / path.name)
        with Image.open(path) as image:
            return image.convert("RGB")

    def changed(self, name, box=None):
        """Takes a screenshot and says whether it differs from the one before."""
        shot = self.shot(name)
        before, self.last_shot = self.last_shot, shot
        if before is None:
            return True
        if box:
            return ImageChops.difference(before.crop(box), shot.crop(box)).getbbox() is not None
        return ImageChops.difference(before, shot).getbbox() is not None

    def wait_image(self, seen, timeout=10.0):
        return self.viewer.wait_event("image", start=seen, timeout=timeout)

    def switch(self, name, key):
        """Presses a key that opens another image and measures the time until that image is drawn."""
        viewer = self.viewer
        seen = len(viewer.events)
        before = time.monotonic_ns()
        viewer.xdotool("key", key)
        event = self.wait_image(seen)
        record = {"name": name, "redraw_us": None, "end_to_end_us": None, "worst_us": None}
        if event:
            record["end_to_end_us"] = (int(event["t_ns"]) - before) // 1000
            record["size"] = "{} x {} px".format(event["width"], event["height"])
        else:
            self.expect(False, name + ": no image was drawn")
        viewer.steps.append(record)
        time.sleep(0.2)
        return event


def view_part(session):
    viewer = session.start([str(session.folder / "b-photo.jpg")])
    session.expect(viewer.wait_event("image", timeout=20.0) is not None, "the image was not drawn")
    time.sleep(0.3)
    viewer.move("pointer to the image", 700, 500)
    session.changed("opened")
    for index in range(5):
        viewer.wheel("wheel up {}".format(index + 1), True)
    session.expect(session.changed("wheel-in"), "the wheel did not zoom in")
    for index in range(5):
        viewer.wheel("wheel down {}".format(index + 1), False)
    session.expect(session.changed("wheel-out"), "the wheel did not zoom out")
    for name, key in (("key +", "plus"), ("key numpad +", "KP_Add"), ("key -", "minus"), ("key numpad -", "KP_Subtract")):
        viewer.key(name, key)
        session.expect(session.changed("key-zoom"), name + " did not change the view")
    viewer.key("key + (again)", "plus")
    viewer.drag("drag the image", 700, 500, 1500, 900, moves=12)
    session.expect(session.changed("dragged"), "dragging did not move the image")
    viewer.drag("drag the image past the edge", 1500, 900, 30, 30, moves=12)
    session.changed("dragged-out")
    viewer.key("key C", "c")
    session.expect(session.changed("fitted"), "C did not fit the image")
    viewer.key("key R", "r")
    session.expect(session.changed("rotated"), "R did not rotate the image")
    viewer.key("key Shift+R", "shift+r")
    session.expect(session.changed("rotated-back"), "Shift+R did not rotate the image")
    for name, key in (("key Right", "Right"), ("key Right (2)", "Right"), ("key Left", "Left"), ("key Left (2)", "Left")):
        session.switch(name, key)
        session.expect(session.changed("switched"), name + " did not switch the image")
    sizes = []
    for name, key in (("key D", "d"), ("key W", "w"), ("key A", "a"), ("key S", "s")):
        event = session.switch(name, key)
        sizes.append((event["width"], event["height"]) if event else None)
    session.expect(sizes[0] == ("240", "320"), "D did not open the next image: {}".format(sizes[0]))
    session.expect(sizes[1] not in (sizes[0], ("4000", "3000")), "W did not open the next image: {}".format(sizes[1]))
    session.expect(sizes[2] == sizes[0], "A did not open the previous image: {}".format(sizes[2]))
    session.expect(sizes[3] == ("4000", "3000"), "S did not open the previous image: {}".format(sizes[3]))
    time.sleep(REST + 0.3)
    help_box = (viewer.width // 2 - 200, viewer.height // 2 - 200, viewer.width // 2 + 200, viewer.height // 2 + 200)
    without = session.shot("help-before")
    viewer.key("key H (show)", "h")
    session.expect(not same(session.shot("help"), without, help_box), "H did not show the keyboard shortcuts")
    viewer.key("key H (hide)", "h")
    session.expect(same(session.shot("help-hidden"), without), "H did not hide the keyboard shortcuts")
    viewer.key("key F11 (window)", "F11", )
    time.sleep(0.4)
    session.expect(session.changed("windowed"), "F11 did not leave fullscreen mode")
    viewer.key("key F11 (fullscreen)", "F11")
    time.sleep(0.4)
    session.changed("fullscreen")


def panel_part(session):
    viewer = session.viewer
    panel_box = (viewer.panel_x(), 0, viewer.width, 510)
    session.changed("before-panel")
    viewer.open_panel()
    session.expect(session.changed("panel", panel_box), "the settings panel did not show")
    for slider in ("brightness", "contrast"):
        viewer.drag("slider " + slider, *viewer.slider(slider, 0.5), *viewer.slider(slider, 0.85), moves=10)
        session.expect(session.changed("slider-" + slider, (0, 0, 1600, 1080)), slider + " did not change the image")
    viewer.click_at("button Invert", *viewer.invert())
    session.expect(session.changed("invert", (0, 0, 1600, 1080)), "Invert did not change the image")
    viewer.click_at("button Reset", *viewer.reset())
    session.expect(session.changed("reset", (0, 0, 1600, 1080)), "Reset did not change the image")
    viewer.drag("slider interval", *viewer.slider("interval", 0.45), *viewer.slider("interval", 0.2), moves=10)
    interval = session.config()["slideshow"]["interval_ms"]
    session.expect(interval != 5000 and interval % 100 == 0, "the interval slider gave {} ms".format(interval))
    for name in ("rotate_right", "rotate_left", "rotate_left", "fit"):
        viewer.click_at("button " + name, *viewer.action(name))
        session.expect(session.changed("action-" + name, (0, 0, 1600, 1080)) or name == "fit", name + " did not change the image")
    viewer.click_at("button save", *viewer.action("save"))
    time.sleep(0.5)
    session.changed("saved")
    for choice in ("date_modified", "size", "type", "name"):
        viewer.click_at("drop-down Sort By", *viewer.sort_field())
        viewer.click_at("choice " + choice, *viewer.sort_choice(choice))
        session.expect(session.config()["sort_by"] == choice, "Sort By {} is not in config.toml".format(choice))
    shown = session.folder / "b-photo.jpg"
    for choice, title in (("path", str(shown)), ("program_name", "pixelview"), ("file_name", shown.name)):
        viewer.click_at("drop-down Window Title", *viewer.title_field())
        viewer.click_at("choice " + choice, *viewer.title_choice(choice))
        session.expect(session.config()["window"]["title"] == choice, "Window Title {} is not in config.toml".format(choice))
        session.expect(viewer.window_name() == title, "Window Title {}: the title is {!r}, expected {!r}".format(choice, viewer.window_name(), title))
    for name in ("gray", "white", "checkerboard", "black"):
        viewer.click_at("background " + name, *viewer.background(name))
        session.expect(session.config()["window"]["background"] == name, "background {} is not in config.toml".format(name))
    for name, key in (("always_on_top", ("window", "always_on_top")), ("shuffle", ("slideshow", "shuffle")), ("repeat", ("slideshow", "repeat"))):
        viewer.click_at("toggle " + name, *viewer.toggle(name))
        session.expect(session.config()[key[0]][key[1]] is True, "{} is not on in config.toml".format(name))
        viewer.click_at("toggle " + name + " (off)", *viewer.toggle(name))
        session.expect(session.config()[key[0]][key[1]] is False, "{} is not off in config.toml".format(name))
    viewer.click_at("toggle fullscreen (window)", *viewer.toggle("fullscreen"))
    time.sleep(0.5)
    session.expect(session.changed("toggle-window"), "the toggle Fullscreen did not leave fullscreen mode")
    viewer.key("key F11 (back)", "F11")
    time.sleep(0.5)
    viewer.open_panel()
    viewer.click_at("number field", *viewer.interval_field())
    session.expect(session.changed("picker", panel_box), "the time picker did not open")
    viewer.move("pointer beside the controls", *viewer.at(60, 20))
    session.changed("picker-idle", panel_box)
    viewer.move("pointer out of the panel", 400, 400)
    time.sleep(REST + 0.3)
    session.expect(not session.changed("picker-kept", panel_box), "the panel hid while the time picker was open")
    viewer.click_at("picker minutes up", *viewer.picker(1, "up"))
    viewer.click_at("picker seconds down", *viewer.picker(2, "down"))
    viewer.click_at("picker OK", *viewer.picker_ok())
    interval = session.config()["slideshow"]["interval_ms"]
    session.expect(interval >= 60_000, "the time picker gave {} ms".format(interval))
    viewer.open_panel()
    session.changed("panel-after-picker")
    viewer.move("hover Save", *viewer.action("save"))
    time.sleep(0.8)
    session.expect(session.changed("tooltip", panel_box), "no tooltip showed")
    viewer.move("pointer out of the panel (2)", 400, 400)
    time.sleep(REST + 0.3)
    session.expect(session.changed("panel-hidden", panel_box), "the settings panel did not hide")
    viewer.key("key Escape", "Escape")
    time.sleep(0.4)
    session.expect(not viewer.alive(), "Escape did not quit")
    viewer.close()


def panel_rest_part(session):
    """Moving the pointer shows the settings panel; it hides after 2 seconds of rest outside the panel."""
    viewer = session.start([str(session.folder / "a-photo-320x240.png")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    # The image is 1440 wide in the window centre, so this part of the panel lies on the background.
    box = (1700, 0, viewer.width, 400)
    hidden = session.shot("rest-start").crop(box)
    session.expect(hidden.getbbox() is None, "the settings panel shows at the start without a movement of the pointer")

    def visible(name):
        return not same(session.shot(name).crop(box), hidden)

    viewer.move("pointer moves on the image", 700, 500)
    moved = time.monotonic() - 0.25
    session.expect(visible("rest-moved"), "moving the pointer on the image did not show the settings panel")
    time.sleep(max(0.0, moved + REST - 0.8 - time.monotonic()))
    session.expect(visible("rest-before"), "the settings panel hid before {} s of rest".format(REST))
    time.sleep(max(0.0, moved + REST + 0.3 - time.monotonic()))
    session.expect(not visible("rest-after"), "the settings panel did not hide after {} s of rest".format(REST))
    viewer.move("pointer moves on the image (2)", 720, 520)
    viewer.move("pointer onto the panel", *viewer.at(60, 20))
    time.sleep(REST + 0.6)
    session.expect(visible("rest-on-panel"), "the settings panel hid while the pointer rested on it")
    viewer.move("pointer leaves the panel", 700, 500)
    time.sleep(REST + 0.3)
    session.expect(not visible("rest-left"), "the settings panel did not hide after the pointer left it and rested")
    viewer.drag("drag the image (panel hidden)", 700, 500, 600, 520, moves=6)
    session.expect(not visible("rest-drag"), "dragging the image showed the settings panel")
    viewer.close()


def view_and_panel_part(session):
    view_part(session)
    panel_part(session)


def slideshow_part(session):
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 400\nshuffle = false\nrepeat = true\n'
    viewer = session.start([str(session.folder / "a-photo-320x240.png")], config)
    session.expect(viewer.wait_event("image", timeout=20.0) is not None, "the image was not drawn")
    time.sleep(0.3)
    seen = len(viewer.events)
    viewer.key("key F5 (start)", "F5")
    time.sleep(3.0)
    shown = [fields for kind, fields in viewer.events[seen:] if kind == "image"]
    session.expect(len(shown) >= 4, "the slideshow showed {} images in 3 s at 0.4 s".format(len(shown)))
    times = [int(fields["t_ns"]) for fields in shown]
    gaps = [(b - a) / 1e6 for a, b in zip(times, times[1:])]
    print("slideshow gaps ms", ["{:.0f}".format(gap) for gap in gaps], flush=True)
    viewer.key("key Space (pause)", "space")
    time.sleep(0.2)
    seen = len(viewer.events)
    time.sleep(1.2)
    session.expect(not [1 for kind, _ in viewer.events[seen:] if kind == "image"], "the slideshow went on while paused")
    viewer.key("key Space (continue)", "space")
    time.sleep(1.2)
    session.expect([1 for kind, _ in viewer.events[seen:] if kind == "image"], "the slideshow did not continue")
    session.switch("key Right in the slideshow", "Right")
    viewer.key("key F5 (stop)", "F5")
    time.sleep(0.3)
    seen = len(viewer.events)
    time.sleep(1.2)
    session.expect(not [1 for kind, _ in viewer.events[seen:] if kind == "image"], "the slideshow went on after S")
    viewer.key("key Escape", "Escape")
    time.sleep(0.3)
    viewer.close()
    return gaps


def same(first, second, box=None):
    if box:
        first, second = first.crop(box), second.crop(box)
    return ImageChops.difference(first, second).getbbox() is None


def animation_part(session):
    """Space pauses and continues, comma and period step and pause."""
    viewer = session.start([str(IMAGES / "gif-animated.gif")])
    session.expect(viewer.wait_event("image", timeout=20.0) is not None, "the animation was not drawn")
    time.sleep(0.5)
    first = session.shot("animation-1")
    time.sleep(0.7)
    session.expect(not same(first, session.shot("animation-2")), "the animation does not play")
    viewer.key("key Space (pause animation)", "space")
    paused = session.shot("animation-paused")
    time.sleep(1.2)
    session.expect(same(paused, session.shot("animation-paused-2")), "the animation went on while paused")
    viewer.key("key period", "period")
    after = session.shot("animation-next")
    session.expect(not same(paused, after), "period did not show the next frame")
    viewer.key("key comma", "comma")
    session.expect(same(paused, session.shot("animation-previous")), "comma did not show the previous frame")
    viewer.key("key Space (continue animation)", "space")
    time.sleep(0.2)
    first = session.shot("animation-3")
    time.sleep(0.7)
    session.expect(not same(first, session.shot("animation-4")), "the animation did not continue")
    viewer.key("key period (while playing)", "period")
    stepped = session.shot("animation-stepped")
    time.sleep(1.2)
    session.expect(same(stepped, session.shot("animation-stepped-2")), "stepping did not pause playback")
    viewer.close()


def dialog_part(session):
    """An image above 1 GB shows the warning dialog; Cancel keeps the empty window, Open decodes."""
    large = IMAGES / "limit-above-15700x16000.png"
    viewer = session.start([str(large)])
    session.expect(viewer.wait_event("image", timeout=2.0) is None, "the large image was decoded without asking")
    empty_corner = (0, 0, 400, 300)
    shot = session.shot("dialog")
    session.expect(shot.getpixel((100, 100)) == (0, 0, 0), "the window is not empty behind the dialog")
    viewer.click_at("dialog Cancel", *viewer.dialog_button("cancel", large))
    shot = session.shot("dialog-cancelled")
    session.expect(shot.getpixel((viewer.width // 2, viewer.height // 2)) == (0, 0, 0), "Cancel did not close the dialog")
    session.expect(same(shot, shot.point(lambda value: 0), empty_corner), "the window is not empty after Cancel")
    session.expect(viewer.wait_event("image", timeout=1.0) is None, "Cancel decoded the image")
    session.expect(viewer.alive(), "the viewer closed after Cancel")
    viewer.close()
    viewer = session.start([str(large)])
    time.sleep(1.0)
    seen = len(viewer.events)
    viewer.click_at("dialog Open", *viewer.dialog_button("open", large))
    event = viewer.wait_event("image", start=seen, timeout=120.0)
    session.expect(event is not None, "Open did not decode the image")
    if event:
        print("large image after Open: peak_rss_kb", event["peak_rss_kb"], flush=True)
    session.shot("dialog-opened")
    viewer.close()


def failed_part(session):
    """A file that cannot be opened shows its name and the reason; no file shows an empty window."""
    for name in ("not-an-image.xyz", "text-file.jpg"):
        viewer = session.start([str(IMAGES / name)])
        time.sleep(0.8)
        session.expect(viewer.alive(), name + ": the viewer closed")
        shot = session.shot("failed-" + name.split(".")[0])
        centre = shot.crop((viewer.width // 2 - 300, viewer.height // 2 - 100, viewer.width // 2 + 300, viewer.height // 2 + 100))
        session.expect(centre.getbbox() is not None, name + ": no message in the window")
        viewer.close()
    viewer = session.start([])
    session.expect(viewer.wait_event("window", timeout=5.0) is not None, "no window without a file")
    time.sleep(0.3)
    shot = session.shot("empty")
    session.expect(shot.getbbox() is None, "the window without a file is not empty")
    viewer.close()


def exif_orientation(path):
    with Image.open(path) as image:
        return image.getexif().get(0x0112, 1)


def corner_colour(path):
    """The pure colour nearest to the top-left block of the stored pixels."""
    with Image.open(path) as image:
        pixel = image.convert("RGB").getpixel((8, 8))
    return tuple(255 if value >= 128 else 0 for value in pixel)


def save_part(session):
    """Ctrl+S writes the rotation as a tag to a JPEG and as pixels to a PNG, and effects as pixels."""
    jpeg = session.work / "save.jpg"
    png = session.work / "save.png"
    shutil.copy(IMAGES / "jpeg-orientation-1.jpg", jpeg)
    shutil.copy(IMAGES / "png-opaque.png", png)
    with Image.open(jpeg) as image:
        jpeg_pixels = image.convert("RGB").copy()

    viewer = session.start([str(jpeg)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.key("key R (before save)", "r")
    time.sleep(0.5)
    session.expect(exif_orientation(jpeg) == 1, "the JPEG changed without Ctrl+S")
    viewer.key("key Ctrl+S (JPEG rotation)", "ctrl+s")
    time.sleep(0.8)
    session.shot("saved-notice")
    session.expect(exif_orientation(jpeg) == 6, "the JPEG has EXIF orientation {}, expected 6".format(exif_orientation(jpeg)))
    with Image.open(jpeg) as image:
        session.expect(image.size == (240, 180), "the JPEG pixels were written again")
        session.expect(same(jpeg_pixels, image.convert("RGB")), "the JPEG pixels changed")
    viewer.close()

    viewer = session.start([str(jpeg)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.open_panel()
    viewer.click_at("button Invert (before save)", *viewer.invert())
    viewer.click_at("button save (JPEG effect)", *viewer.action("save"))
    time.sleep(1.0)
    session.expect(exif_orientation(jpeg) == 1, "the EXIF orientation is not normal after writing pixels")
    with Image.open(jpeg) as image:
        session.expect(image.size == (180, 240), "the rotated JPEG has size {}".format(image.size))
    session.expect(corner_colour(jpeg) == (255, 255, 0), "the JPEG corner is {}, expected inverted blue".format(corner_colour(jpeg)))
    viewer.close()

    viewer = session.start([str(png)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.key("key Shift+R (before save)", "shift+r")
    viewer.key("key Ctrl+S (PNG rotation)", "ctrl+s")
    time.sleep(0.8)
    with Image.open(png) as image:
        session.expect(image.size == (180, 240), "the rotated PNG has size {}".format(image.size))
    session.expect(corner_colour(png) == (0, 255, 0), "the PNG corner is {}, expected green".format(corner_colour(png)))
    viewer.close()


def is_red(pixel):
    return pixel[0] > 200 and pixel[1] < 60 and pixel[2] < 60


def zoom_part(session):
    """Zooming keeps the point under the pointer or in the window centre and has no upper limit."""
    viewer = session.start([str(IMAGES / "photo-320x240.png")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    # Fitted, the image is 1440 x 1080 at x 240; the red block ends at the screen point (420, 180).
    viewer.move("pointer to the block corner", 420, 180)
    shot = session.shot("zoom-before")
    session.expect(is_red(shot.getpixel((414, 174))) and not is_red(shot.getpixel((426, 186))), "the block corner is not at (420, 180)")
    for index in range(3):
        viewer.wheel("wheel up at the block corner {}".format(index + 1), True)
    shot = session.shot("zoom-pointer")
    session.expect(is_red(shot.getpixel((414, 174))) and not is_red(shot.getpixel((426, 186))), "the point under the pointer moved while zooming")
    session.expect(is_red(shot.getpixel((100, 20))), "the wheel did not zoom in")
    viewer.key("key C (zoom)", "c")
    viewer.key("key + (centre)", "plus")
    # One step is 2^(1/3); the corner moves from (420, 180) away from the centre (960, 540) to (279.6, 86.4).
    shot = session.shot("zoom-centre")
    session.expect(is_red(shot.getpixel((273, 80))) and not is_red(shot.getpixel((286, 93))), "the window centre moved while zooming with the key")
    viewer.move("pointer to the image centre", 960, 540)
    viewer.step("wheel up 60 times", "click", "--repeat", "60", "--delay", "15", "4", settle=1.5)
    shot = session.shot("zoom-pixel")
    # A pixel as wide as the window leaves room for one edge at most in a row and in a column.
    row = shot.crop((0, 540, shot.width, 541)).getcolors(16) or []
    column = shot.crop((960, 0, 961, shot.height)).getcolors(16) or []
    session.expect(1 <= len(row) <= 2 and 1 <= len(column) <= 2, "a pixel is smaller than the window at the largest zoom")
    viewer.wheel("wheel up at the largest zoom", True)
    session.expect(same(shot, session.shot("zoom-pixel-2")), "the largest zoom is not a limit")
    viewer.step("wheel down 120 times", "click", "--repeat", "120", "--delay", "15", "5", settle=2.5)
    session.expect(viewer.alive(), "the viewer closed while zooming out")
    session.shot("zoom-smallest")
    viewer.close()


def alpha_part(session):
    """Transparent pixels show the chosen background; opaque pixels show the image."""
    expected = {
        "black": [(0, 0, 0)],
        "gray": [(128, 128, 128)],
        "white": [(255, 255, 255)],
        "checkerboard": [(0x99, 0x99, 0x99), (0x66, 0x66, 0x66)],
    }
    for name, colours in expected.items():
        config = 'sort_by = "name"\n[window]\nfullscreen = true\nbackground = "{}"\n'.format(name)
        viewer = session.start([str(IMAGES / "png-alpha.png")], config)
        viewer.wait_event("image", timeout=20.0)
        time.sleep(0.3)
        shot = session.shot("alpha-" + name)
        # Fitted, the image is 1440 x 1080 at x 240; its first column has alpha 0, its marks are opaque.
        session.expect(shot.getpixel((242, 540)) in colours, "{}: a transparent pixel shows {}".format(name, shot.getpixel((242, 540))))
        session.expect(is_red(shot.getpixel((300, 60))), "{}: an opaque pixel shows {}".format(name, shot.getpixel((300, 60))))
        viewer.close()


def state_part(session):
    """The window state is stored on quit and used at the next start."""
    viewer = session.start([str(session.folder / "a-photo-320x240.png")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.4)
    session.expect("_NET_WM_STATE_FULLSCREEN" in viewer.window_states(), "without a stored state the window is not fullscreen")
    sizes = {fields["window"] for kind, fields in viewer.events if kind == "frame"}
    screen = "{}x{}".format(viewer.width, viewer.height)
    session.expect(sizes == {screen}, "frames were drawn at {} before the window was fullscreen at {}".format(sorted(sizes - {screen}), screen))
    viewer.key("key F11 (state)", "F11")
    time.sleep(0.6)
    geometry = viewer.sync_geometry()
    session.expect("_NET_WM_STATE_FULLSCREEN" not in viewer.window_states(), "F11 did not leave fullscreen mode")
    viewer.open_panel()
    viewer.click_at("toggle always_on_top (window mode)", *viewer.toggle("always_on_top"))
    time.sleep(0.3)
    session.expect("_NET_WM_STATE_ABOVE" in viewer.window_states(), "Always on Top did not put the window above")
    viewer.click_at("background gray (state)", *viewer.background("gray"))
    edge = viewer.at(0, 200)
    viewer.drag("drag the panel edge", edge[0], edge[1], edge[0] - 60, edge[1], moves=6)
    width = session.config()["window"]["panel_width"]
    session.expect(width == drive.PANEL_WIDTH + 60, "the panel is {} wide after dragging its edge by 60".format(width))
    session.shot("panel-wide")
    viewer.key("key Escape (state)", "Escape")
    time.sleep(0.4)
    viewer.close()
    stored = session.config()["window"]
    session.expect(stored["fullscreen"] is False, "fullscreen is stored as on after F11")
    size = (stored.get("width"), stored.get("height"))
    session.expect(size == geometry[2:], "stored size {}, the window was {}".format(size, geometry[2:]))

    viewer = session.start([], keep_config=True)
    session.expect(viewer.wait_event("window", timeout=5.0) is not None, "no window at the second start")
    time.sleep(0.6)
    again = viewer.sync_geometry()
    states = viewer.window_states()
    session.expect("_NET_WM_STATE_FULLSCREEN" not in states, "the stored window mode was not used")
    session.expect("_NET_WM_STATE_ABOVE" in states, "the stored Always on Top was not used")
    # The window manager may give the window a border in one session and none in the other.
    near = all(abs(now - before) <= 2 for now, before in zip(again, geometry))
    session.expect(near, "the window is at {}, stored was {}".format(again, geometry))
    shot = session.shot("state-restored")
    inside = shot.getpixel((again[0] + again[2] // 2, again[1] + again[3] // 2))
    session.expect(inside == (128, 128, 128), "the stored background was not used: {}".format(inside))
    viewer.close()


def image_events(viewer, seen):
    return [fields for kind, fields in viewer.events[seen:] if kind == "image"]


def slideshow_rules_part(session):
    """Animations play once completely, Repeat off stops at the last image, Shuffle shows each image once."""
    folder = session.work / "show"
    folder.mkdir()
    shutil.copy(IMAGES / "photo-320x240.png", folder / "a.png")
    shutil.copy(IMAGES / "gif-animated.gif", folder / "b.gif")
    shutil.copy(IMAGES / "png-opaque.png", folder / "c.png")
    run_ms = 1800
    template = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = {}\nshuffle = {}\nrepeat = {}\n'
    for interval, held_ms in ((300, run_ms), (2500, 2500)):
        viewer = session.start([str(folder / "a.png")], template.format(interval, "false", "false"))
        viewer.wait_event("image", timeout=20.0)
        time.sleep(0.3)
        seen = len(viewer.events)
        viewer.key("key F5 (animation, interval {} ms)".format(interval), "F5")
        time.sleep((interval + held_ms) / 1000 + 1.5)
        shown = image_events(viewer, seen)
        session.expect(len(shown) == 2, "interval {} ms, Repeat off: {} images after the first, expected 2".format(interval, len(shown)))
        if len(shown) == 2:
            held = (int(shown[1]["t_ns"]) - int(shown[0]["t_ns"])) / 1e6
            print("animation of {} ms at interval {} ms was shown for {:.0f} ms".format(run_ms, interval, held), flush=True)
            session.expect(held_ms - 20 <= held <= held_ms + 150, "the animation was shown for {:.0f} ms, expected {}".format(held, held_ms))
        shot = session.shot("slideshow-last")
        session.expect(is_red(shot.getpixel((300, 60))), "the last image is not kept after the slideshow stopped")
        viewer.close()

    sizes = ["60x80", "80x60", "120x160", "160x120", "240x320", "320x240"]
    folder = session.work / "shuffle"
    folder.mkdir()
    for index, size in enumerate(sizes):
        shutil.copy(IMAGES / "photo-{}.jpg".format(size), folder / "{}.jpg".format(index))
    orders = []
    for _ in range(3):
        viewer = session.start([str(folder / "0.jpg")], template.format(150, "true", "false"))
        viewer.wait_event("image", timeout=20.0)
        time.sleep(0.3)
        seen = len(viewer.events)
        viewer.key("key F5 (shuffle)", "F5")
        time.sleep(1.8)
        order = ["{}x{}".format(fields["width"], fields["height"]) for fields in image_events(viewer, seen)]
        session.expect(sorted(order) == sorted(sizes[1:]), "Shuffle showed {}, expected each other image once".format(order))
        orders.append(order)
        viewer.close()
    session.expect(any(order != sizes[1:] for order in orders), "Shuffle showed the sorted order three times")

    viewer = session.start([str(folder / "0.jpg")], template.format(2000, "false", "true"))
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.open_panel()
    viewer.key("key F5 (interval change)", "F5")
    viewer.drag("slider interval in the slideshow", *viewer.slider("interval", 0.7), *viewer.slider("interval", 0.0), moves=6)
    seen = len(viewer.events)
    time.sleep(1.5)
    count = len(image_events(viewer, seen))
    session.expect(count >= 8, "{} images in 1.5 s after the interval went to 0.1 s".format(count))
    viewer.click_at("number field (typing)", *viewer.interval_field())
    viewer.click_at("picker seconds field", *viewer.picker(2, "value"))
    viewer.step("type 12", "type", "12")
    viewer.click_at("picker OK (typed)", *viewer.picker_ok())
    interval = session.config()["slideshow"]["interval_ms"]
    session.expect(interval == 12_100, "typing 12 seconds beside 100 milliseconds gave {} ms".format(interval))
    viewer.close()


def trash_part(session):
    """Delete moves the shown image to the trash and shows the next image; without Thunar the image stays."""
    # gio uses the trash in XDG_DATA_HOME only for files on the file system of the home folder.
    base = Path(__file__).resolve().parent.parent / "target"
    base.mkdir(exist_ok=True)
    if os.stat(base).st_dev != os.stat(Path.home()).st_dev:
        session.expect(False, "trash: {} is not on the file system of the home folder, not tested".format(base))
        return
    work = Path(tempfile.mkdtemp(prefix="input-test-trash-", dir=base))
    try:
        trash_steps(session, work)
    finally:
        if session.viewer:
            session.viewer.close()
        shutil.rmtree(work)


def fill(folder):
    folder.mkdir(exist_ok=True)
    sizes = {"a.png": "320x240", "b.jpg": "240x320", "c.jpg": "160x120"}
    for name, size in sizes.items():
        shutil.copy(IMAGES / "photo-{}.{}".format(size, name.split(".")[1]), folder / name)
    return sizes


def trash_steps(session, work):
    folder, data = work / "ä images", work / "data"
    sizes = fill(folder)
    trashed = data / "Trash" / "files"
    environment = {"XDG_DATA_HOME": str(data)}

    def press(name, key, expected):
        """Presses a key and checks which image is drawn next; `expected` is a file name or None."""
        seen = len(session.viewer.events)
        record = session.viewer.step(name, "key", key, settle=0.5)
        shown = ["{}x{}".format(fields["width"], fields["height"]) for fields in image_events(session.viewer, seen)]
        wanted = [sizes[expected]] if expected else []
        session.expect(shown == wanted, "{}: drew {}, expected {}".format(name, shown, wanted))
        return record

    viewer = session.start([str(folder / "a.png")], viewer_environment=environment)
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.4)
    press("key Delete (first image)", "Delete", "b.jpg")
    session.expect(not (folder / "a.png").exists(), "Delete left a.png in the folder")
    session.expect((trashed / "a.png").exists(), "a.png is not in the trash")
    info = data / "Trash" / "info" / "a.png.trashinfo"
    session.expect(info.exists() and "/a.png" in info.read_text(encoding="utf-8"), "the trash has no entry with the path of a.png")
    session.shot("trash-moved")
    press("key Left (after Delete)", "Left", "c.jpg")
    press("key Delete (last image)", "Delete", "b.jpg")
    session.expect((trashed / "c.jpg").exists(), "c.jpg is not in the trash")
    press("key Right (one image left)", "Right", None)
    press("key Delete (only image)", "Delete", None)
    session.expect((trashed / "b.jpg").exists(), "b.jpg is not in the trash")
    session.expect(not any(folder.iterdir()), "the folder is not empty: {}".format(sorted(folder.iterdir())))
    session.expect(viewer.alive(), "the viewer closed after the only image was moved to the trash")
    time.sleep(3.5)
    session.expect(session.shot("trash-empty").getbbox() is None, "the window is not empty after the only image was moved to the trash")
    press("key Delete (empty window)", "Delete", None)
    viewer.close()

    fill(folder)
    template = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 1500\nshuffle = false\nrepeat = true\n'
    viewer = session.start([str(folder / "a.png")], template, viewer_environment=environment)
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.key("key F5 (trash)", "F5")
    seen = len(viewer.events)
    press("key Delete (slideshow)", "Delete", "b.jpg")
    session.expect((trashed / "a.2.png").exists() or len(list(trashed.glob("a*.png"))) == 2, "the second a.png is not in the trash")
    time.sleep(3.6)
    shown = ["{}x{}".format(fields["width"], fields["height"]) for fields in image_events(viewer, seen)]
    wanted = [sizes[name] for name in ("b.jpg", "c.jpg", "b.jpg")]
    session.expect(shown == wanted, "the slideshow after Delete showed {}, expected {}".format(shown, wanted))
    viewer.close()

    fill(folder)
    tools = work / "tools"
    tools.mkdir()
    os.symlink(shutil.which("gio"), tools / "gio")
    before = sorted(path.name for path in trashed.iterdir())
    viewer = session.start([str(folder / "a.png")], viewer_environment=dict(environment, PATH=str(tools)))
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.4)
    clean = session.shot("trash-before-refusal")
    press("key Delete (without Thunar)", "Delete", None)
    session.expect((folder / "a.png").exists(), "without Thunar a.png left the folder")
    session.expect(sorted(path.name for path in trashed.iterdir()) == before, "without Thunar the trash changed")
    session.expect(not same(clean, session.shot("trash-refused")), "without Thunar no message is shown")
    viewer.close()


def report(session, steps, refresh, out):
    frame_ms = 1000.0 / refresh
    lines = [["input", "redraw_ms", "worst_redraw_ms", "end_to_end_ms", "slow"]]
    slow = 0
    for step in steps:
        if step["redraw_us"] is None and step["end_to_end_us"] is None:
            lines.append([step["name"], "-", "-", "-", ""])
            continue
        worst = step["worst_us"] if step["worst_us"] is not None else step["end_to_end_us"]
        is_slow = worst / 1000.0 > frame_ms
        slow += is_slow
        lines.append([
            step["name"],
            "-" if step["redraw_us"] is None else "{:.2f}".format(step["redraw_us"] / 1000.0),
            "-" if step["worst_us"] is None else "{:.2f}".format(step["worst_us"] / 1000.0),
            "{:.2f}".format(step["end_to_end_us"] / 1000.0),
            "slow" if is_slow else "",
        ])
    for line in lines:
        print("\t".join(line))
    if out:
        with open(out, "w", encoding="utf-8", newline="") as target:
            csv.writer(target, delimiter="\t", lineterminator="\n").writerows(lines)
    print("{} inputs, {} slower than one frame ({:.2f} ms at {} Hz), {} problems".format(len(steps), slow, frame_ms, refresh, len(session.problems)))
    return slow


def main():
    parser = argparse.ArgumentParser(description="Control pixelview with simulated input and measure the redraw times.")
    parser.add_argument("binary")
    parser.add_argument("display")
    parser.add_argument("--out")
    parser.add_argument("--shots")
    parser.add_argument("--refresh", type=float, default=60.0)
    parser.add_argument("--only", action="append", help="run only this part, e.g. zoom (may be given several times)")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        session = Session(options, work)
        parts = (view_and_panel_part, panel_rest_part, slideshow_part, animation_part, failed_part, save_part, zoom_part, alpha_part,
                 slideshow_rules_part, state_part, trash_part, dialog_part)
        try:
            for part in parts:
                if options.only and part.__name__.removesuffix("_part") not in options.only:
                    continue
                part(session)
        finally:
            if session.viewer:
                session.viewer.close()
            session.collect_steps()
        report(session, session.steps, options.refresh, options.out)
    return 1 if session.problems else 0


if __name__ == "__main__":
    sys.exit(main())
