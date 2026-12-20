"""Starts pixelview and controls it with simulated mouse and keyboard input (xdotool).

Each step records the time from the input to the redrawn window, as the viewer reports it with
--timing (from the arrival of the event) and as this script sees it (from before xdotool starts).
"""

import os
import subprocess
import threading
import time

# The places of the controls, as src/ui.rs lays them out at the default panel width and scale 1.
# x counts from the left edge of the panel, y from the line under the name and version at its top
# (ABOUT pixels below its top edge: the row of 22, 2 above the line, the line and 5 below it).
PANEL_WIDTH = 236
MARGIN = 8
ABOUT = 30
CONTROL_X = 128
CONTENT_RIGHT = PANEL_WIDTH - 12
TOGGLE_STEP = 21
BUTTON_STEP = 25
ROWS = {
    "options": 48,
    "actions": 78,
    "sort": 108,
    "title": 138,
    "reset": 180,
    "brightness": 208,
    "contrast": 236,
    "effects": 272,
    "interval": 340,
    "interval_field": 366,
    "transparency": 408,
}
TOGGLES = ("always_on_top", "slideshow", "shuffle", "repeat", "fullscreen")
ACTIONS = ("fit", "rotate_left", "rotate_right", "save")
BACKGROUNDS = ("black", "gray", "white", "checkerboard")
SORT_CHOICES = ("name", "date_modified", "size", "type")
TITLE_CHOICES = ("file_name", "path", "program_name")
CHOICE_HEIGHT = 24
SLIDER_KNOB = 6
PICKER_COLUMN_X = 43
PICKER_COLUMN_STEP = 51
PICKER_UP_Y = 412
PICKER_VALUE_Y = 434
PICKER_DOWN_Y = 456
PICKER_OK = (190, 482)
DIALOG_COLUMNS = 57
# The section Video at the top of the panel while a video is shown; it moves every row above down.
VIDEO_ROWS = {"playback": 48, "volume": 78}
VIDEO_SHIFT = 99
# The time bar at the bottom of the window, which shows with the panel while a video is shown:
# its height, the inset of its play button (20 wide), its right padding and the gap between the
# parts; times use 7 pixels a letter.
BAR_HEIGHT = 30
BAR_BUTTON_INSET = 5
BAR_BUTTON = 20
BAR_PAD = 12
TIME_GAP = 6
LETTER = 7
VOLUME_SLIDER_END = CONTROL_X + 70
MUTE_X = CONTROL_X + 70 + 6 + 10
TIME_X = CONTROL_X + 20 + 6


def parse(line):
    """Turns 'timing input name=key redraw_us=12 t_ns=5' into ('input', {...})."""
    parts = line.split()
    if len(parts) < 2 or parts[0] != "timing":
        return None
    fields = dict(part.split("=", 1) for part in parts[2:])
    return parts[1], fields


class Viewer:
    def __init__(self, binary, arguments, display, config_home, width=1920, height=1080, timing=True, viewer_environment=None):
        """`viewer_environment` is set for the viewer only, not for xdotool and the screenshot tool."""
        self.environment = dict(os.environ, DISPLAY=display, XDG_CONFIG_HOME=config_home, PIXELVIEW_AUDIO_OUTPUT="null")
        self.width = width
        self.height = height
        self.origin = (0, 0)
        self.events = []
        self.lines = []
        self.steps = []
        self.started_ns = time.monotonic_ns()
        options = ["--timing"] if timing else []
        self.process = subprocess.Popen(
            [binary, *options, *arguments],
            env=dict(self.environment, **(viewer_environment or {})),
            stderr=subprocess.PIPE,
            text=True,
        )
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        for line in self.process.stderr:
            self.lines.append(line)
            event = parse(line)
            if event:
                self.events.append(event)

    def wait_event(self, kind, start=0, timeout=10.0):
        """Returns the first event of `kind` at index `start` or later."""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            for kind_seen, fields in self.events[start:]:
                if kind_seen == kind:
                    return fields
            time.sleep(0.002)
        return None

    def xdotool(self, *arguments):
        subprocess.run(["xdotool", *arguments], env=self.environment, check=True, timeout=10)

    def step(self, name, *arguments, settle=0.25):
        """Sends one input and records how long the redraw took. Returns the record."""
        seen = len(self.events)
        before_ns = time.monotonic_ns()
        self.xdotool(*arguments)
        deadline = time.monotonic() + settle
        redraw = None
        while time.monotonic() < deadline and redraw is None:
            for kind, fields in self.events[seen:]:
                if kind == "input" and int(fields["t_ns"]) >= before_ns:
                    redraw = fields
                    break
            time.sleep(0.001)
        time.sleep(max(0.0, deadline - time.monotonic()))
        record = {"name": name, "redraw_us": None, "end_to_end_us": None, "worst_us": None}
        if redraw:
            later = [int(f["redraw_us"]) for k, f in self.events[seen:] if k == "input"]
            record["redraw_us"] = int(redraw["redraw_us"])
            record["end_to_end_us"] = (int(redraw["t_ns"]) - before_ns) // 1000
            record["worst_us"] = max(later)
        self.steps.append(record)
        return record

    def key(self, name, keys):
        return self.step(name, "key", keys)

    def move(self, name, x, y):
        return self.step(name, "mousemove", str(x), str(y))

    def click_at(self, name, x, y):
        self.move(name + " (pointer)", x, y)
        return self.step(name, "click", "1")

    def wheel(self, name, up):
        return self.step(name, "click", "4" if up else "5")

    def drag(self, name, from_x, from_y, to_x, to_y, moves=8):
        self.move(name + " (pointer)", from_x, from_y)
        self.step(name + " (press)", "mousedown", "1")
        for index in range(1, moves + 1):
            x = from_x + (to_x - from_x) * index // moves
            y = from_y + (to_y - from_y) * index // moves
            self.step(name, "mousemove", str(x), str(y), settle=0.05)
        return self.step(name + " (release)", "mouseup", "1")

    def panel_x(self):
        return self.origin[0] + self.width - MARGIN - PANEL_WIDTH

    def at(self, x, y, panel_width=PANEL_WIDTH):
        """Screen coordinates of a point given relative to the panel, below its name and version."""
        left = self.origin[0] + self.width - MARGIN - panel_width
        return (left + x, self.origin[1] + MARGIN + ABOUT + y)

    def window_id(self):
        found = subprocess.run(
            ["xdotool", "search", "--all", "--onlyvisible", "--pid", str(self.process.pid), "--class", "pixelview"],
            env=self.environment, check=True, capture_output=True, text=True, timeout=10,
        )
        return found.stdout.split()[0]

    def sync_geometry(self):
        """Reads where the window is and how large, for the points of the panel."""
        shell = subprocess.run(
            ["xdotool", "getwindowgeometry", "--shell", self.window_id()],
            env=self.environment, check=True, capture_output=True, text=True, timeout=10,
        )
        values = dict(line.split("=", 1) for line in shell.stdout.split())
        self.origin = (int(values["X"]), int(values["Y"]))
        self.width, self.height = int(values["WIDTH"]), int(values["HEIGHT"])
        return self.origin + (self.width, self.height)

    def window_states(self):
        """The _NET_WM_STATE atoms of the window, e.g. _NET_WM_STATE_ABOVE."""
        shown = subprocess.run(
            ["xprop", "-id", self.window_id(), "_NET_WM_STATE"],
            env=self.environment, check=True, capture_output=True, text=True, timeout=10,
        )
        return shown.stdout

    def toggle(self, name):
        return self.at(CONTROL_X + TOGGLES.index(name) * TOGGLE_STEP + 10, ROWS["options"])

    def action(self, name):
        return self.at(CONTROL_X + ACTIONS.index(name) * BUTTON_STEP + 10, ROWS["actions"])

    def background(self, name):
        return self.at(CONTROL_X + BACKGROUNDS.index(name) * BUTTON_STEP + 10, ROWS["transparency"])

    def invert(self):
        return self.at(CONTROL_X + 10, ROWS["effects"])

    def reset(self):
        return self.at(CONTENT_RIGHT - 28, ROWS["reset"])

    def sort_field(self):
        return self.at(CONTROL_X + 40, ROWS["sort"])

    def sort_choice(self, name):
        y = ROWS["sort"] + CHOICE_HEIGHT * (SORT_CHOICES.index(name) + 1)
        return self.at(CONTROL_X + 40, y)

    def title_field(self):
        return self.at(CONTROL_X + 40, ROWS["title"])

    def title_choice(self, name):
        y = ROWS["title"] + CHOICE_HEIGHT * (TITLE_CHOICES.index(name) + 1)
        return self.at(CONTROL_X + 40, y)

    def window_name(self):
        result = subprocess.run(
            ["xdotool", "getwindowname", self.window_id()],
            env=self.environment, check=True, capture_output=True, text=True, timeout=10,
        )
        return result.stdout.rstrip("\n")

    def interval_field(self):
        return self.at(CONTROL_X + 40, ROWS["interval_field"])

    def picker(self, column, part):
        """A point of the time picker: part is 'up', 'value' or 'down', column 0 (hours) to 3."""
        y = {"up": PICKER_UP_Y, "value": PICKER_VALUE_Y, "down": PICKER_DOWN_Y}[part]
        return self.at(PICKER_COLUMN_X + column * PICKER_COLUMN_STEP, y)

    def picker_ok(self):
        return self.at(*PICKER_OK)

    def dialog_button(self, name, path):
        """Centre of the button Open or Cancel in the warning dialog for the file `path`.

        The dialog is 520 wide and 164 high in the window centre; a path longer than one line of
        57 characters adds 20 per further line.
        """
        lines, rest = 1, str(path)
        while len(rest) > DIALOG_COLUMNS:
            cut = rest.rfind("/", 1, DIALOG_COLUMNS)
            rest = rest[cut + 1 if cut > 0 else DIALOG_COLUMNS:]
            lines += 1
        height = 164 + 20 * (lines - 1)
        right = {"open": 168, "cancel": 88}[name]
        return (self.width // 2 + 260 - right + 36, self.height // 2 + height // 2 - 36 + 12)

    def slider(self, row, position):
        """Point on a slider for a position from 0 to 1."""
        start = CONTROL_X + SLIDER_KNOB
        end = CONTENT_RIGHT - SLIDER_KNOB
        return self.at(round(start + (end - start) * position), ROWS[row])

    def play_button(self):
        return self.at(CONTROL_X + 10, VIDEO_ROWS["playback"])

    def bar_top(self):
        return self.origin[1] + self.height - MARGIN - BAR_HEIGHT

    def time_bar(self, position, letters=4, bar_end=None):
        """Screen point on the track of the time bar for a position from 0 to 1; `letters` is the
        length of the longer of its two times, `bar_end` its right edge when the panel shortens it."""
        right = bar_end if bar_end is not None else self.width - MARGIN
        start = MARGIN + BAR_BUTTON_INSET + BAR_BUTTON + 2 * TIME_GAP + letters * LETTER + SLIDER_KNOB
        end = right - BAR_PAD - TIME_GAP - letters * LETTER - SLIDER_KNOB
        return (self.origin[0] + round(start + (end - start) * position), self.bar_top() + BAR_HEIGHT // 2)

    def bar_button(self):
        return (self.origin[0] + MARGIN + BAR_BUTTON_INSET + BAR_BUTTON // 2, self.bar_top() + BAR_HEIGHT // 2)

    def volume_slider(self, position):
        start, end = CONTROL_X + SLIDER_KNOB, VOLUME_SLIDER_END - SLIDER_KNOB
        return self.at(round(start + (end - start) * position), VIDEO_ROWS["volume"])

    def mute_button(self):
        return self.at(MUTE_X, VIDEO_ROWS["volume"])

    def open_panel(self):
        self.move("show settings panel", self.origin[0] + self.width - 5, self.origin[1] + 5)
        self.move("pointer into panel", *self.at(60, 20))

    def screenshot(self, path, crop=None):
        subprocess.run(["import", "-window", "root", path], env=self.environment, check=True, timeout=20)
        if crop:
            geometry = "{}x{}+{}+{}".format(crop[2], crop[3], crop[0], crop[1])
            subprocess.run(["magick", path, "-crop", geometry, "+repage", path], check=True, timeout=20)

    def alive(self):
        return self.process.poll() is None

    def close(self):
        if self.alive():
            self.process.terminate()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait(timeout=5)
        self.reader.join(timeout=2)
