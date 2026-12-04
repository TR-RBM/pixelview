"""Controls pixelview with simulated input and measures the time from each input to the redrawn window.

Usage: python3 tests/input_test.py BINARY DISPLAY [--out FILE.tsv] [--shots DIR] [--refresh HZ]

The display must be a test display (Xvfb with a window manager), not a desktop someone works on.
The script copies the images it works on to a temporary folder, so that Save changes no test image.

Two times are written for each input: redraw_ms runs from the arrival of the event in the viewer to
the frame handed to the display server, end_to_end_ms from just before xdotool is started to the
same moment. An input is reported as slow when redraw_ms is longer than one frame at the refresh rate.
"""

import argparse
import csv
import shutil
import sys
import tempfile
import time
import tomllib
from pathlib import Path

from PIL import Image, ImageChops

import drive

IMAGES = Path(__file__).resolve().parent / "images"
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
        self.viewer = None
        self.last_shot = None

    def start(self, arguments, config_text=None):
        if config_text is not None:
            (self.config_home / "pixelview").mkdir(parents=True, exist_ok=True)
            (self.config_home / "pixelview" / "config.toml").write_text(config_text, encoding="utf-8")
        self.viewer = drive.Viewer(self.options.binary, arguments, self.options.display, str(self.config_home))
        return self.viewer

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
    viewer.key("key F11 (window)", "F11", )
    time.sleep(0.4)
    session.expect(session.changed("windowed"), "F11 did not leave fullscreen mode")
    viewer.key("key F11 (fullscreen)", "F11")
    time.sleep(0.4)
    session.changed("fullscreen")


def panel_part(session):
    viewer = session.viewer
    panel_box = (viewer.panel_x(), 0, viewer.width, 480)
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
    session.expect(session.changed("panel-hidden", panel_box), "the settings panel did not hide")
    viewer.key("key Escape", "Escape")
    time.sleep(0.4)
    session.expect(not viewer.alive(), "Escape did not quit")
    viewer.close()


def slideshow_part(session):
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 400\nshuffle = false\nrepeat = true\n'
    viewer = session.start([str(session.folder / "a-photo-320x240.png")], config)
    session.expect(viewer.wait_event("image", timeout=20.0) is not None, "the image was not drawn")
    time.sleep(0.3)
    seen = len(viewer.events)
    viewer.key("key S (start)", "s")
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
    viewer.key("key S (stop)", "s")
    time.sleep(0.3)
    seen = len(viewer.events)
    time.sleep(1.2)
    session.expect(not [1 for kind, _ in viewer.events[seen:] if kind == "image"], "the slideshow went on after S")
    viewer.key("key Escape", "Escape")
    time.sleep(0.3)
    viewer.close()
    return gaps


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
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        session = Session(options, work)
        steps = []
        try:
            view_part(session)
            panel_part(session)
            steps += session.viewer.steps
            slideshow_part(session)
            steps += session.viewer.steps
        finally:
            if session.viewer:
                session.viewer.close()
        report(session, steps, options.refresh, options.out)
    return 1 if session.problems else 0


if __name__ == "__main__":
    sys.exit(main())
