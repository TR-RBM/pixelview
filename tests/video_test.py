"""Plays videos in pixelview, controls them with simulated input and checks how videos behave.

Usage: python3 tests/video_test.py BINARY DISPLAY [--out FILE.tsv] [--shots DIR] [--refresh HZ] [--only PART]

Needs the videos of tests/make_videos.sh and the helper pixelview-video next to BINARY. The display
must be a test display (Xvfb with a window manager). Sound goes to mpv's null output (drive.py sets
PIXELVIEW_AUDIO_OUTPUT). The files are copied to a temporary folder, so that no test file changes.

Besides the time from each input to the redrawn window (as input_test.py), the time from an input
that moves the video (seek, frame step) to the first drawn frame of the new place is written as a
step of its own, named "... to the new frame".
"""

import argparse
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import drive
from PIL import Image

from input_test import IMAGES, Session, report, same

VIDEOS = Path(__file__).resolve().parent / "videos"
VIDEO = VIDEOS / "h264-1080p30.mp4"
FRAME = 1 / 30


class VideoSession(Session):
    def start(self, arguments, config_text=None, keep_config=False, viewer_environment=None):
        """Closes the viewer before, so that no two viewers play at the same time."""
        if self.viewer:
            self.viewer.close()
        return super().start(arguments, config_text, keep_config, viewer_environment)


def video_frames(viewer, start=0):
    """The drawn video frames from event `start` on: (t_ns, time, width, height)."""
    frames = []
    for kind, fields in viewer.events[start:]:
        if kind == "video":
            width, height = (int(side) for side in fields["frame"].split("x"))
            frames.append((int(fields["t_ns"]), float(fields["time"]), width, height))
    return frames


def last_time(viewer):
    frames = video_frames(viewer)
    return frames[-1][1] if frames else None


def wait_frame(viewer, start, wanted, timeout=5.0):
    """The first drawn video frame from event `start` on whose time meets `wanted`."""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for frame in video_frames(viewer, start):
            if wanted(frame[1]):
                return frame
        time.sleep(0.002)
    return None


def effect(session, name, wanted, *arguments, timeout=5.0):
    """Sends one input, records its redraw, then the time until a frame whose time meets `wanted` is drawn."""
    viewer = session.viewer
    print("effect", name, flush=True)
    seen = len(viewer.events)
    before = time.monotonic_ns()
    viewer.step(name, *arguments, settle=0.05)
    frame = wait_frame(viewer, seen, wanted, timeout)
    record = {"name": name + " to the new frame", "redraw_us": None, "end_to_end_us": None, "worst_us": None}
    if frame is None:
        times = [round(frame[1], 3) for frame in video_frames(viewer, seen)]
        session.expect(False, "{}: no frame of the new place was drawn; frames after the input: {} {}".format(name, times[:4], times[-4:]))
    else:
        record["end_to_end_us"] = (frame[0] - before) // 1000
    viewer.steps.append(record)
    time.sleep(0.3)
    return frame


def note(session, text):
    session.notes.append(text)
    print("NOTE", text, flush=True)


def folder_with_video(session, name="mixed", video=VIDEO):
    folder = session.work / name
    folder.mkdir()
    shutil.copy(IMAGES / "photo-320x240.png", folder / "a-image.png")
    shutil.copy(video, folder / "b-video.mp4")
    shutil.copy(IMAGES / "photo-240x320.jpg", folder / "c-image.jpg")
    return folder


def long_video(session):
    """The test video looped to 60 s, so that slow steps such as screenshots do not reach its end."""
    video = session.work / "long.mp4"
    if not video.exists():
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-stream_loop", "5", "-i", str(VIDEO), "-c", "copy", str(video)],
                       check=True, timeout=120)
    return video


def frozen(viewer, seconds):
    """Whether no video frame was drawn for `seconds`."""
    seen = len(viewer.events)
    time.sleep(seconds)
    return not video_frames(viewer, seen)


def volume_at(position):
    """The volume the viewer sets for a click at a position of the volume slider, which drive.py rounds to a pixel."""
    start, end = drive.CONTROL_X + drive.SLIDER_KNOB, drive.VOLUME_SLIDER_END - drive.SLIDER_KNOB
    x = round(start + (end - start) * position)
    return round((x - start) / (end - start) * 100)


def config_sound(session):
    return session.config().get("sound", {})


def play_part(session):
    """A 1080p video opened from the command line shows its first frame and plays in real time."""
    folder = folder_with_video(session)
    viewer = session.start([str(folder / "b-video.mp4")])
    event = viewer.wait_event("image", timeout=20.0)
    session.expect(event is not None, "the video was not drawn")
    if event is None:
        return
    first = video_frames(viewer)[0]
    note(session, "first frame: drawn {:.1f} ms after process start, time {:.3f} s, frame {}x{}".format(
        (first[0] - viewer.started_ns) / 1e6, first[1], first[2], first[3]))
    time.sleep(5.0)
    frames = [frame for frame in video_frames(viewer) if frame[0] >= first[0] + 1_000_000_000]
    span = (frames[-1][0] - frames[0][0]) / 1e9
    rate = (len(frames) - 1) / span
    advance = (frames[-1][1] - frames[0][1]) / span
    gaps = [(b[0] - a[0]) / 1e6 for a, b in zip(frames, frames[1:])]
    repeats = sum(1 for a, b in zip(frames, frames[1:]) if b[1] <= a[1])
    note(session, "playback over {:.2f} s: {:.2f} frames/s drawn, video time {:.4f} s per second, longest gap {:.1f} ms, {} frames without a new time".format(
        span, rate, advance, max(gaps), repeats))
    session.expect(29.0 <= rate <= 31.0, "drawn {:.2f} frames/s, the video has 30".format(rate))
    session.expect(abs(advance - 1.0) < 0.02, "video time advanced {:.4f} s per second".format(advance))
    session.expect(viewer.window_name() == "b-video.mp4", "window title {!r}".format(viewer.window_name()))
    session.shot("video-playing")


def keys_part(session):
    """The keys of a playing video."""
    folder = folder_with_video(session, "long", long_video(session))
    viewer = session.start([str(folder / "b-video.mp4")])
    viewer.wait_event("image", timeout=20.0)
    viewer.move("pointer to the video", 900, 500)
    time.sleep(2.5)
    viewer.key("key Space (pause)", "space")
    time.sleep(0.2)
    session.expect(frozen(viewer, 1.0), "frames came after Space paused the video")
    session.shot("video-paused")
    paused_at = last_time(viewer)
    effect(session, "key period (next frame)", lambda t: abs(t - (paused_at + FRAME)) < 0.005, "key", "period")
    effect(session, "key comma (previous frame)", lambda t: abs(t - paused_at) < 0.005, "key", "comma")
    session.expect(frozen(viewer, 0.5), "frames came after a frame step")
    viewer.key("key Space (play)", "space")
    time.sleep(1.0)
    session.expect(not frozen(viewer, 0.3), "Space did not play the video again")
    before = last_time(viewer)
    effect(session, "key Shift+Right (forward 5 s)", lambda t: t >= before + 4.5, "key", "shift+Right")
    before = last_time(viewer)
    effect(session, "key Shift+Left (back 5 s)", lambda t: t <= before - 4.0, "key", "shift+Left")
    viewer.key("key Down (volume)", "Down")
    session.shot("volume-down")
    session.expect(config_sound(session).get("volume") == 95, "Down: stored volume {}".format(config_sound(session)))
    viewer.key("key Up (volume)", "Up")
    session.expect(config_sound(session).get("volume") == 100, "Up: stored volume {}".format(config_sound(session)))
    viewer.key("key Up (volume at 100)", "Up")
    session.expect(config_sound(session).get("volume") == 100, "Up above 100: stored volume {}".format(config_sound(session)))
    viewer.key("key M (mute on)", "m")
    session.shot("mute-on")
    session.expect(config_sound(session).get("mute") is True, "M: stored mute {}".format(config_sound(session)))
    viewer.key("key M (mute off)", "m")
    session.expect(config_sound(session).get("mute") is False, "M again: stored mute {}".format(config_sound(session)))
    time.sleep(3.2)
    viewer.key("key H (shortcuts)", "h")
    session.shot("shortcuts")
    viewer.key("key H (close shortcuts)", "h")
    seen = len(viewer.events)
    viewer.key("key Left (previous file)", "Left")
    shown = viewer.wait_event("image", start=seen, timeout=5.0)
    session.expect(shown and shown["width"] == "320", "Left from the video showed {}".format(shown))
    time.sleep(0.3)
    seen = len(viewer.events)
    viewer.key("key D (next file, the video)", "d")
    shown = viewer.wait_event("image", start=seen, timeout=5.0)
    session.expect(shown and shown["width"] == "1920", "D from the image showed {}".format(shown))
    session.expect(not frozen(viewer, 0.5), "the video did not play after D")
    seen = len(viewer.events)
    viewer.key("key W (next file, an image)", "w")
    shown = viewer.wait_event("image", start=seen, timeout=5.0)
    session.expect(shown and shown["width"] == "240", "W from the video showed {}".format(shown))
    seen = len(viewer.events)
    viewer.key("key A (previous file, the video)", "a")
    shown = viewer.wait_event("image", start=seen, timeout=5.0)
    session.expect(shown and shown["width"] == "1920", "A showed {}".format(shown))
    time.sleep(0.5)


def panel_part(session):
    """The section Video of the settings panel."""
    viewer = session.start([str(session.work / "long" / "b-video.mp4")])
    viewer.wait_event("image", timeout=20.0)
    viewer.open_panel()
    time.sleep(0.3)
    session.shot("panel-video")
    viewer.move("pointer to Pause", *viewer.play_button())
    time.sleep(0.8)
    session.shot("tooltip-pause")
    viewer.step("button Pause", "click", "1")
    time.sleep(0.2)
    session.expect(frozen(viewer, 0.8), "frames came after the button Pause")
    session.shot("panel-paused")
    time_bar_steps(session)
    viewer.move("pointer to the play button of the time bar", *viewer.bar_button())
    time.sleep(0.8)
    session.shot("time-bar-tooltip")
    viewer.step("time bar button Play", "click", "1")
    session.expect(not frozen(viewer, 0.5), "the play button of the time bar did not play the video")
    viewer.step("time bar button Pause", "click", "1")
    time.sleep(0.2)
    session.expect(frozen(viewer, 0.5), "the pause button of the time bar did not pause the video")
    viewer.step("time bar button Play again", "click", "1")
    session.expect(not frozen(viewer, 0.5), "the play button of the time bar did not play again")
    x, y = viewer.time_bar(0.25)
    viewer.move("pointer to the time bar at 25 % (playing)", x, y)
    effect(session, "click the time bar at 25 % (playing)", lambda t: 14.4 <= t <= 15.6, "click", "1")
    session.expect(not frozen(viewer, 0.5), "the video did not play on after a click on the time bar")
    x0, y0 = viewer.time_bar(0.4)
    x1, _ = viewer.time_bar(0.6)
    viewer.step("drag the time bar while playing (press)", "mousedown", "1")
    for index in range(1, 5):
        viewer.step("drag the time bar while playing", "mousemove", str(x0 + (x1 - x0) * index // 4), str(y0), settle=0.05)
    time.sleep(0.4)
    session.expect(frozen(viewer, 0.8), "the video played on while the time bar was held")
    effect(session, "release the time bar at 60 % (it was playing)", lambda t: 36.0 <= t <= 37.0, "mouseup", "1")
    session.expect(not frozen(viewer, 0.5), "the video did not play again after the drag")
    viewer.move("pointer to the volume slider", *viewer.volume_slider(0.3))
    viewer.step("click Volume at 30 %", "click", "1")
    session.expect(config_sound(session).get("volume") == volume_at(0.3), "Volume slider at 30 %: stored {}".format(config_sound(session)))
    viewer.wheel("wheel up on Volume", True)
    # One click of xdotool arrives as two wheel steps of winit on X11, as for zooming.
    session.expect(config_sound(session).get("volume") in (volume_at(0.3) + 5, volume_at(0.3) + 10),
                   "wheel on Volume: stored {}".format(config_sound(session)))
    note(session, "one wheel click on Volume: {} to {}".format(volume_at(0.3), config_sound(session).get("volume")))
    x0, y0 = viewer.volume_slider(0.35)
    x1, _ = viewer.volume_slider(0.8)
    viewer.step("drag Volume (press)", "mousedown", "1")
    for index in range(1, 7):
        viewer.step("drag Volume", "mousemove", str(x0 + (x1 - x0) * index // 6), str(y0), settle=0.05)
    viewer.step("drag Volume (release)", "mouseup", "1")
    session.expect(config_sound(session).get("volume") == volume_at(0.8), "Volume dragged to 80 %: stored {}".format(config_sound(session)))
    viewer.move("pointer to Mute", *viewer.mute_button())
    viewer.step("button Mute (on)", "click", "1")
    session.expect(config_sound(session).get("mute") is True, "button Mute: stored {}".format(config_sound(session)))
    time.sleep(0.7)
    session.shot("panel-muted")
    viewer.step("button Mute (off)", "click", "1")
    session.expect(config_sound(session).get("mute") is False, "button Mute again: stored {}".format(config_sound(session)))
    viewer.move("pointer back to the time", *viewer.at(drive.TIME_X + 20, drive.VIDEO_ROWS["playback"]))
    session.shot("panel-time")


def time_bar_steps(session):
    """The time bar while the video of 1:00 is paused near its start: it shows with the panel, a time
    label follows the pointer on the track, a click lands on its time, a drag shows keyframes on the way
    and lands on its time when released, the wheel jumps 5 s, a notice stays above it, and it stays
    while the pointer rests on it."""
    viewer = session.viewer
    top = viewer.bar_top()
    box = (viewer.origin[0], top - 30, viewer.origin[0] + viewer.width, top + drive.BAR_HEIGHT)
    session.last_shot = None
    session.changed("time-bar", box)
    x, y = viewer.time_bar(0.5)
    viewer.move("pointer to the time bar at 50 %", x, y)
    time.sleep(0.1)
    session.expect(session.changed("time-bar-hover", box), "no time label showed over the time bar")
    viewer.move("pointer along the time bar to 60 %", *viewer.time_bar(0.6))
    time.sleep(0.1)
    session.expect(session.changed("time-bar-hover-moved", box), "the time label did not follow the pointer")
    viewer.move("pointer back to the time bar at 50 %", x, y)
    effect(session, "click the time bar at 50 % (paused)", lambda t: 29.4 <= t <= 30.6, "click", "1")
    x0, y0 = viewer.time_bar(0.5)
    x1, _ = viewer.time_bar(0.2)
    viewer.step("drag the time bar (press)", "mousedown", "1")
    for index in range(1, 6):
        viewer.step("drag the time bar", "mousemove", str(x0 + (x1 - x0) * index // 6), str(y0), settle=0.05)
    # The pointer rests at 20 %, so the seek that waited for the last frame lands exactly on 12 s.
    effect(session, "drag the time bar to 20 %", lambda t: 11.9 <= t <= 12.1, "mousemove", str(x1), str(y0))
    session.shot("time-bar-drag")
    viewer.step("release the time bar at 20 %", "mouseup", "1")
    session.expect(frozen(viewer, 0.5), "the paused video played after the drag")
    seen = len(viewer.events)
    viewer.wheel("wheel up on the time bar", True)
    frame = wait_frame(viewer, seen, lambda t: t >= 16.4)
    session.expect(frame is not None, "the wheel on the time bar did not jump forward")
    note(session, "one wheel click on the time bar: 12 s to {:.2f} s".format(frame[1] if frame else -1))
    viewer.key("key Down (a notice over the time bar)", "Down")
    time.sleep(0.2)
    session.shot("time-bar-notice")
    viewer.key("key Up (volume back)", "Up")
    time.sleep(3.2)
    session.changed("time-bar-held-before", box)
    time.sleep(2.5)
    session.expect(not session.changed("time-bar-held", box), "the time bar hid while the pointer rested on it")


def sparse_video(session):
    """30 s with one frame every 2 s, so that no frame lies within 0.5 s of most seek targets."""
    video = session.work / "sparse.mp4"
    if not video.exists():
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=0.5",
                        "-t", "30", "-pix_fmt", "yuv420p", "-c:v", "libx264", str(video)], check=True, timeout=60)
    return video


def bar_cases_part(session):
    """Cases of the time bar found by a review: a file switch during a drag, a slideshow held at the
    end, a release the window never gets, and a video whose frames lie 2 s apart."""
    folder = session.work / "bar-switch"
    folder.mkdir()
    for name in ("a.mp4", "b.mp4"):
        shutil.copy(long_video(session), folder / name)
    viewer = session.start([str(folder / "a.mp4")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    viewer.key("key Space (pause a.mp4)", "space")
    x, y = viewer.time_bar(0.5)
    viewer.move("pointer to the time bar (a.mp4)", x - 5, y)
    viewer.move("pointer onto the time bar at 50 % (a.mp4)", x, y)
    viewer.step("press on the time bar at 50 % (a.mp4)", "mousedown", "1")
    seen = len(viewer.events)
    viewer.key("key D while the button is held (to b.mp4)", "d")
    session.expect(viewer.wait_event("image", start=seen, timeout=10.0) is not None, "b.mp4 was not shown")
    time.sleep(1.0)
    seen = len(viewer.events)
    viewer.step("release the time bar (b.mp4)", "mouseup", "1")
    time.sleep(0.8)
    times = [round(frame[1], 2) for frame in video_frames(viewer, seen)]
    session.expect(times and max(times) < 10.0, "b.mp4 jumped to the drag target of a.mp4 on release: {}".format(times[-4:]))
    viewer.close()

    folder = session.work / "bar-slideshow"
    folder.mkdir()
    for name in ("a.mp4", "b.mp4", "c.mp4"):
        shutil.copy(short_video(session, 4), folder / name)
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 1000\nrepeat = false\n'
    viewer = session.start([str(folder / "a.mp4")], config)
    viewer.wait_event("image", timeout=20.0)
    viewer.key("key F5 (slideshow of three videos)", "F5")
    x, y = viewer.time_bar(1.0)
    viewer.move("pointer to the time bar (slideshow)", x - 5, y)
    viewer.move("pointer onto the end of the time bar (slideshow)", x, y)
    viewer.step("press on the end of the time bar (slideshow)", "mousedown", "1")
    seen = len(viewer.events)
    time.sleep(2.5)
    session.expect(viewer.wait_event("image", start=seen, timeout=0.1) is None, "the slideshow went on while the time bar was held")
    viewer.step("release the end of the time bar (slideshow)", "mouseup", "1")
    session.expect(viewer.wait_event("image", start=seen, timeout=5.0) is not None, "the slideshow did not go on after the release at the end")
    viewer.close()

    viewer = session.start([str(long_video(session))])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    viewer.key("key Space (pause, lost release)", "space")
    x, y = viewer.time_bar(0.5)
    viewer.move("pointer to the time bar (lost release)", x - 5, y)
    viewer.move("pointer onto the time bar at 50 % (lost release)", x, y)
    viewer.step("press on the time bar at 50 % (lost release)", "mousedown", "1")
    window = viewer.window_id()
    viewer.xdotool("windowunmap", window)
    time.sleep(0.3)
    viewer.xdotool("mouseup", "1")
    viewer.xdotool("windowmap", window)
    time.sleep(1.0)
    seen = len(viewer.events)
    left, _ = viewer.time_bar(0.2)
    centre_y = viewer.origin[1] + viewer.height // 2
    viewer.move("pointer moves after the lost release", left, centre_y)
    viewer.move("pointer moves after the lost release", left + 20, centre_y + 20)
    viewer.step("click on the image after the lost release", "click", "1")
    time.sleep(0.8)
    times = [round(frame[1], 2) for frame in video_frames(viewer, seen)]
    session.expect(all(time_ >= 25.0 for time_ in times), "pointer moves after a lost release still seeked: {}".format(times))
    viewer.close()

    viewer = session.start([str(sparse_video(session))])
    viewer.wait_event("image", timeout=20.0)
    sparse_start = len(viewer.events)
    time.sleep(0.5)
    viewer.key("key Space (pause the sparse video)", "space")
    # 35 % is 10.5 s, at least 0.5 s from every frame, so no frame ever reaches the seek's target.
    x, y = viewer.time_bar(0.35)
    viewer.move("pointer to the time bar (sparse video)", x - 5, y)
    viewer.move("pointer onto the time bar at 35 % (sparse video)", x, y)
    viewer.step("click the time bar at 35 % (sparse video)", "click", "1")
    time.sleep(0.5)
    viewer.key("key Space (play the sparse video from 10.5 s)", "space")
    time.sleep(5.5)
    viewer.key("key Space (pause the sparse video near 16 s)", "space")
    time.sleep(0.5)
    # Paused on frame 14 or 16, a jump of 5 s shows frame 20 or 22; from the old target 10.5 s it would show 16.
    effect(session, "key Shift+Right (sparse video, 6 s after a seek, paused)", lambda t: t >= 19.9, "key", "shift+Right")
    note(session, "sparse frames: {}".format([round(frame[1], 2) for frame in video_frames(viewer, sparse_start)]))
    viewer.close()


def end_part(session):
    """At the end the last frame stays; Space then plays from the start, also after a seek past the end while paused."""
    viewer = session.start([str(session.work / "mixed" / "b-video.mp4")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    viewer.key("key Space (pause before the end)", "space")
    time.sleep(0.3)
    for index in range(3):
        before = last_time(viewer)
        effect(session, "key Shift+Right ({} of 3, paused, past the end)".format(index + 1), lambda t: t >= min(before + 4.5, 9.9), "key", "shift+Right")
    effect(session, "key Space (paused at the end, from the start)", lambda t: t < 1.0, "key", "space")
    session.expect(not frozen(viewer, 0.5), "Space after a paused seek to the end did not play")
    before = last_time(viewer)
    effect(session, "key Shift+Right (playing, to 5 s)", lambda t: t >= before + 4.5, "key", "shift+Right")
    session.expect(wait_frame(viewer, len(viewer.events), lambda t: t >= 9.9, timeout=8.0) is not None, "the video did not play to its end")
    time.sleep(1.0)
    at_end = last_time(viewer)
    first = session.shot("video-end")
    session.expect(frozen(viewer, 1.5), "frames came after the end")
    session.expect(same(first, session.shot("video-end-later")), "the window changed after the end")
    note(session, "last frame shown at the end: time {:.4f} s".format(at_end))
    session.expect(at_end is not None and at_end >= 9.9, "the last frame shown has time {}".format(at_end))
    effect(session, "key Space (at the end, from the start)", lambda t: t < 1.0, "key", "space")
    session.expect(not frozen(viewer, 0.5), "Space at the end did not play")


def slideshow_part(session):
    """A video in a slideshow plays to its end, then the slideshow goes on."""
    short = session.work / "short.mp4"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(VIDEO), "-t", "3", "-c", "copy", str(short)],
                   check=True, timeout=60)
    folder = folder_with_video(session, "slideshow", short)
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 1000\nrepeat = false\n'
    viewer = session.start([str(folder / "a-image.png")], config)
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    seen = len(viewer.events)
    viewer.key("key F5 (slideshow)", "F5")
    deadline = time.monotonic() + 12.0
    shown = []
    while time.monotonic() < deadline and len(shown) < 2:
        shown = [fields for kind, fields in viewer.events[seen:] if kind == "image"]
        time.sleep(0.05)
    session.expect([fields["width"] for fields in shown] == ["1920", "240"], "the slideshow showed {}".format(shown))
    if len(shown) == 2:
        video_start = int(shown[0]["t_ns"])
        after = int(shown[1]["t_ns"])
        frames = [frame for frame in video_frames(viewer, seen) if frame[0] < after]
        note(session, "slideshow: video shown {:.2f} s, last frame time {:.3f} s, next image {:.0f} ms after the last frame".format(
            (after - video_start) / 1e9, frames[-1][1], (after - frames[-1][0]) / 1e6))
        session.expect(frames[-1][1] >= 2.9, "the slideshow went on at video time {}".format(frames[-1][1]))
        session.expect((after - video_start) / 1e9 >= 2.9, "the video was shown only {:.2f} s".format((after - video_start) / 1e9))
    viewer.close()


def save_part(session):
    """Ctrl+S on a video saves nothing and shows a notice."""
    folder = folder_with_video(session, "save")
    target = folder / "b-video.mp4"
    before = target.read_bytes()
    viewer = session.start([str(target)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    viewer.key("key Ctrl+S (video)", "ctrl+s")
    time.sleep(0.2)
    session.shot("save-video")
    time.sleep(1.0)
    session.expect(target.read_bytes() == before, "Ctrl+S changed the video file")
    viewer.close()


def title_part(session):
    """The window title follows the setting Window Title for a video."""
    folder = folder_with_video(session, "title")
    for setting, wanted in (("file_name", "b-video.mp4"), ("path", str(folder / "b-video.mp4")), ("program_name", "pixelview")):
        viewer = session.start([str(folder / "b-video.mp4")], '[window]\nfullscreen = true\ntitle = "{}"\n'.format(setting))
        viewer.wait_event("image", timeout=20.0)
        time.sleep(0.3)
        name = viewer.window_name()
        note(session, "title {}: {!r}".format(setting, name))
        session.expect(name == wanted, "title {}: {!r}, expected {!r}".format(setting, name, wanted))
        viewer.close()


def window_part(session):
    """Window size, zoom, pan, rotation and fullscreen; the helper renders at the size the video is shown."""
    folder = folder_with_video(session, "window")
    config = '[window]\nfullscreen = false\nwidth = 800\nheight = 600\nx = 100\ny = 100\n'
    viewer = session.start([str(folder / "b-video.mp4")], config)
    viewer.wait_event("image", timeout=20.0)
    time.sleep(1.0)
    viewer.sync_geometry()

    def sizes(seen):
        return sorted({"{}x{}".format(frame[2], frame[3]) for frame in video_frames(viewer, seen)})

    note(session, "window {}x{}: frames {}".format(viewer.width, viewer.height, sizes(0)))
    session.shot("window-800x600")
    viewer.move("show the panel and the time bar (800x600)", viewer.origin[0] + 200, viewer.origin[1] + 200)
    viewer.move("pointer moves (800x600)", viewer.origin[0] + 210, viewer.origin[1] + 210)
    time.sleep(0.3)
    session.shot("window-800x600-bar")
    centre = (viewer.origin[0] + viewer.width // 2, viewer.origin[1] + viewer.height // 2)
    viewer.move("pointer to the video centre", *centre)
    time.sleep(2.5)
    seen = len(viewer.events)
    for index in range(4):
        viewer.wheel("wheel up {} (video)".format(index + 1), True)
    time.sleep(0.5)
    note(session, "after 4 wheel steps up: frames {}".format(sizes(seen)))
    session.shot("window-zoomed")
    viewer.drag("drag the video", centre[0], centre[1], centre[0] - 150, centre[1] - 100, moves=8)
    session.shot("window-moved")
    seen = len(viewer.events)
    viewer.key("key C (video)", "c")
    viewer.key("key R (video)", "r")
    time.sleep(0.5)
    note(session, "rotated and fitted: frames {}".format(sizes(seen)))
    session.shot("window-rotated")
    viewer.key("key Shift+R (video)", "shift+r")
    seen = len(viewer.events)
    viewer.key("key F11 (video to fullscreen)", "F11")
    time.sleep(1.0)
    note(session, "fullscreen: frames {}".format(sizes(seen)))
    session.shot("window-fullscreen")
    viewer.close()

    viewer = session.start([str(VIDEOS / "h264-2160p30.mp4")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(1.5)
    note(session, "2160p video in 1920x1080: frames {}".format(sizes(0)))
    session.expect(sizes(0) == ["1920x1080"], "the 2160p video came in frames {}".format(sizes(0)))
    viewer.close()


def helper_pid(viewer):
    """The process id of the viewer's helper, from the children of its threads."""
    for task in Path("/proc/{}/task".format(viewer.process.pid)).iterdir():
        for child in (task / "children").read_text().split():
            if Path("/proc/{}/comm".format(child)).read_text().strip().startswith("pixelview-vide"):
                return int(child)
    return None


def errors_part(session):
    """Errors of the video player show in the window; the viewer neither ends nor hangs."""
    folder = session.work / "errors"
    folder.mkdir()
    shutil.copy(VIDEOS / "h264-broken.mp4", folder / "broken.mp4")
    (folder / "text.mp4").write_text("not a video\n", encoding="utf-8")
    for name, wait in (("broken.mp4", 6.0), ("text.mp4", 3.0)):
        viewer = session.start([str(folder / name)])
        time.sleep(wait)
        session.expect(viewer.alive(), name + ": the viewer ended")
        session.shot("error-" + name.split(".")[0])
        viewer.key("key Escape ({})".format(name), "Escape")
        session.expect(viewer.process.wait(timeout=5) == 0, name + ": Escape did not end the viewer")

    viewer = session.start([str(VIDEO)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(1.0)
    pid = helper_pid(viewer)
    session.expect(pid is not None, "no helper process found")
    if pid:
        os.kill(pid, signal.SIGKILL)
        time.sleep(0.5)
        session.shot("error-helper-killed")
        session.expect(viewer.alive(), "the viewer ended with its helper")
        session.expect(frozen(viewer, 0.5), "frames came after the helper was killed")
        time.sleep(3.0)
        viewer.key("key Space (helper gone)", "space")
        session.shot("error-helper-killed-space")
        viewer.key("key Right (after the helper ended)", "Right")
        session.expect(viewer.alive(), "the viewer ended after Space without a helper")
    viewer.close()

    alone = session.work / "alone"
    alone.mkdir()
    shutil.copy(session.options.binary, alone / "pixelview")
    session.options_binary = session.options.binary
    session.options.binary = str(alone / "pixelview")
    try:
        viewer = session.start([str(VIDEO)])
        time.sleep(2.0)
        session.expect(viewer.alive(), "without the helper the viewer ended")
        session.shot("error-helper-missing")
        viewer.close()
    finally:
        session.options.binary = session.options_binary


def delete_part(session):
    """Delete ends the helper, then moves the video to the trash and shows the next file."""
    base = Path(__file__).resolve().parent.parent / "target"
    base.mkdir(exist_ok=True)
    if os.stat(base).st_dev != os.stat(Path.home()).st_dev:
        session.expect(False, "delete: {} is not on the file system of the home folder, not tested".format(base))
        return
    work = Path(tempfile.mkdtemp(prefix="video-test-trash-", dir=base))
    try:
        folder = work / "files"
        folder.mkdir()
        shutil.copy(IMAGES / "photo-320x240.png", folder / "a-image.png")
        shutil.copy(VIDEO, folder / "b-video.mp4")
        shutil.copy(IMAGES / "photo-240x320.jpg", folder / "c-image.jpg")
        data = work / "data"
        viewer = session.start([str(folder / "b-video.mp4")], viewer_environment={"XDG_DATA_HOME": str(data)})
        viewer.wait_event("image", timeout=20.0)
        time.sleep(1.0)
        pid = helper_pid(viewer)
        seen = len(viewer.events)
        before = time.monotonic_ns()
        viewer.xdotool("key", "Delete")
        helper_gone = file_gone = None
        deadline = time.monotonic() + 6.0
        while time.monotonic() < deadline and (helper_gone is None or file_gone is None):
            now = time.monotonic_ns()
            if helper_gone is None and not Path("/proc/{}".format(pid)).exists():
                helper_gone = now
            if file_gone is None and not (folder / "b-video.mp4").exists():
                file_gone = now
            time.sleep(0.001)
        shown = viewer.wait_event("image", start=seen, timeout=5.0)
        session.expect(shown and shown["width"] == "240", "after Delete the viewer showed {}".format(shown))
        session.expect((data / "Trash" / "files" / "b-video.mp4").exists(), "the video is not in the trash")
        session.expect(helper_gone is not None and file_gone is not None and helper_gone <= file_gone,
                       "the helper ended at {} and the file left at {}".format(helper_gone, file_gone))
        if helper_gone and file_gone:
            note(session, "Delete: helper ended {:.0f} ms and the file left {:.0f} ms after the key".format(
                (helper_gone - before) / 1e6, (file_gone - before) / 1e6))
        session.shot("delete-video")
        viewer.close()
    finally:
        if session.viewer:
            session.viewer.close()
        shutil.rmtree(work)


def seek_burst_part(session):
    """Three Shift+Right in one burst while paused reach the end; Space then plays from the start."""
    viewer = session.start([str(folder_with_video(session, "burst") / "b-video.mp4")])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(1.0)
    viewer.key("key Space (pause at 1 s)", "space")
    time.sleep(0.3)
    effect(session, "keys Shift+Right x3 in one burst (paused, past the end)", lambda t: t >= 9.9,
           "key", "shift+Right", "shift+Right", "shift+Right")
    effect(session, "key Space (after the burst, from the start)", lambda t: t < 1.0, "key", "space")
    session.expect(not frozen(viewer, 0.5), "Space after a burst of seeks to the end did not play")


def short_video(session, seconds):
    video = session.work / "short-{}.mp4".format(seconds)
    if not video.exists():
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(VIDEO), "-t", str(seconds), "-c", "copy", str(video)],
                       check=True, timeout=60)
    return video


def failing_trash(session):
    """A folder for PATH with a Thunar and a gio that fails after 2 s, so that a Delete waits and then fails."""
    tools = session.work / "failing-trash"
    if not tools.exists():
        tools.mkdir()
        (tools / "thunar").write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        (tools / "gio").write_text("#!/bin/sh\nsleep 2\necho 'gio: file:///test: Trashing failed for the test' >&2\nexit 1\n", encoding="utf-8")
        for tool in ("thunar", "gio"):
            (tools / tool).chmod(0o755)
    return {"PATH": "{}:{}".format(tools, os.environ.get("PATH", ""))}


def trash_failure_part(session):
    """While a 2160p video is moved to the trash its last frame stays as it was; if the trash fails, the video comes back paused where it was."""
    folder = session.work / "trash-failure"
    folder.mkdir()
    shutil.copy(VIDEOS / "h264-2160p30.mp4", folder / "video.mp4")
    viewer = session.start([str(folder / "video.mp4")], viewer_environment=failing_trash(session))
    viewer.wait_event("image", timeout=20.0)
    time.sleep(1.5)
    viewer.key("key Space (pause)", "space")
    time.sleep(0.5)
    paused_at = last_time(viewer)
    before = session.shot("trash-failure-before")
    viewer.key("key Delete (trash that fails after 2 s)", "Delete")
    # Opening and closing the shortcut page redraws the middle of the window from the still.
    viewer.key("key H (shortcuts, during the trash)", "h")
    viewer.key("key H (close shortcuts, during the trash)", "h")
    still = session.shot("trash-failure-still")
    picture = (0, 0, 1920, 1000)
    session.expect(same(before, still, picture), "the still shown during the trash differs from the paused frame")
    time.sleep(3.0)
    session.expect((folder / "video.mp4").exists(), "the video left its folder although the trash failed")
    back = session.shot("trash-failure-back")
    session.expect(same(before, back, picture), "after the failed trash the window differs from the paused frame")
    shown = last_time(viewer)
    session.expect(shown is not None and paused_at is not None and abs(shown - paused_at) < 0.02,
                   "after the failed trash the video shows time {}, it was paused at {}".format(shown, paused_at))
    session.expect(frozen(viewer, 1.0), "after the failed trash the video plays, it was paused")
    viewer.key("key Space (play after the failed trash)", "space")
    session.expect(not frozen(viewer, 0.5), "Space after the failed trash did not play")
    viewer.close()


def rotated_video(session):
    """2 s of a blue picture with a red block at its top left, stored 640x360 with a display rotation of 90 degrees."""
    video = session.work / "rotated.mp4"
    if not video.exists():
        plain = session.work / "rotated-plain.mp4"
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=blue:size=640x360:rate=30",
                        "-t", "2", "-vf", "drawbox=x=0:y=0:w=160:h=90:color=red:t=fill", "-c:v", "libx264", "-pix_fmt", "yuv420p", str(plain)],
                       check=True, timeout=60)
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-display_rotation", "90", "-i", str(plain), "-c", "copy", str(video)],
                       check=True, timeout=60)
    return video


def red(pixel):
    return pixel[0] > 180 and pixel[1] < 80 and pixel[2] < 80


def red_corner(shot, box):
    """Which corner of `box` (x0, y0, x1, y1) is red: tl, tr, bl or br, or None."""
    x0, y0, x1, y1 = box
    inset = 20
    corners = {"tl": (x0 + inset, y0 + inset), "tr": (x1 - inset, y0 + inset), "bl": (x0 + inset, y1 - inset), "br": (x1 - inset, y1 - inset)}
    found = [name for name, point in corners.items() if red(shot.getpixel(point)[:3])]
    return found[0] if len(found) == 1 else None


def rotation_part(session):
    """A video with a display rotation shows turned as ffmpeg shows it; R and Shift+R turn it further."""
    video = rotated_video(session)
    reference = session.work / "rotated-reference.png"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(video), "-frames:v", "1", str(reference)], check=True, timeout=60)
    with Image.open(reference) as image:
        size = image.size
        wanted = red_corner(image.convert("RGB"), (0, 0, size[0] - 1, size[1] - 1))
    note(session, "ffmpeg shows the rotated video {}x{} with the red block at {}".format(size[0], size[1], wanted))
    viewer = session.start([str(video)])
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.5)
    shot = session.shot("video-rotated").convert("RGB")
    width = round(1080 * size[0] / size[1])
    box = ((1920 - width) // 2, 0, (1920 + width) // 2 - 1, 1079)
    session.expect(shot.getpixel((100, 540))[:3] == (0, 0, 0), "the rotated video fills the window side, pixel {}".format(shot.getpixel((100, 540))))
    session.expect(red_corner(shot, box) == wanted, "the red block shows at {}, ffmpeg shows it at {}".format(red_corner(shot, box), wanted))
    viewer.key("key R (rotated video)", "r")
    time.sleep(0.3)
    turned = session.shot("video-rotated-r").convert("RGB")
    session.expect(turned.getpixel((100, 540))[:3] != (0, 0, 0), "after R the video does not fill the window width")
    viewer.key("key Shift+R (rotated video)", "shift+r")
    time.sleep(0.3)
    back = session.shot("video-rotated-back").convert("RGB")
    session.expect(red_corner(back, box) == wanted, "after R and Shift+R the red block shows at {}".format(red_corner(back, box)))
    viewer.close()


def slideshow_video_part(session):
    """A video opened in a paused slideshow stays paused; Play on an ended video in a running slideshow plays it."""
    folder = folder_with_video(session, "slideshow-pause", long_video(session))
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 60000\nrepeat = false\n'
    viewer = session.start([str(folder / "a-image.png")], config)
    viewer.wait_event("image", timeout=20.0)
    time.sleep(0.3)
    viewer.key("key F5 (slideshow)", "F5")
    viewer.key("key Space (pause the slideshow)", "space")
    seen = len(viewer.events)
    viewer.key("key Right (to the video, slideshow paused)", "Right")
    session.expect(viewer.wait_event("image", start=seen, timeout=10.0) is not None, "the video was not shown")
    time.sleep(0.5)
    session.expect(frozen(viewer, 1.0), "the video plays although the slideshow is paused")
    viewer.open_panel()
    time.sleep(0.3)
    session.shot("slideshow-paused-video")
    viewer.move("pointer to Play", *viewer.play_button())
    effect(session, "button Play (paused slideshow)", lambda t: t > 0.01, "click", "1")
    session.expect(not frozen(viewer, 0.5), "the button Play did not play the video")
    viewer.close()

    folder = session.work / "slideshow-ended"
    folder.mkdir()
    shutil.copy(short_video(session, 2), folder / "a-video.mp4")
    shutil.copy(IMAGES / "photo-240x320.jpg", folder / "b-image.jpg")
    viewer = session.start([str(folder / "a-video.mp4")], config)
    viewer.wait_event("image", timeout=20.0)
    viewer.key("key F5 (slideshow on the video)", "F5")
    session.expect(wait_frame(viewer, 0, lambda t: t >= 1.9, timeout=6.0) is not None, "the video did not play to its end")
    time.sleep(0.5)
    viewer.open_panel()
    time.sleep(0.3)
    viewer.move("pointer to Play", *viewer.play_button())
    effect(session, "button Play (ended video, running slideshow)", lambda t: t < 1.0, "click", "1")
    session.expect(not frozen(viewer, 0.5), "the button Play on the ended video did not play it")
    viewer.close()


def repeat_part(session):
    """A slideshow of a single video with Repeat on plays the video again."""
    folder = session.work / "repeat"
    folder.mkdir()
    shutil.copy(short_video(session, 2), folder / "only.mp4")
    config = 'sort_by = "name"\n[window]\nfullscreen = true\n[slideshow]\ninterval_ms = 500\nrepeat = true\n'
    viewer = session.start([str(folder / "only.mp4")], config)
    viewer.wait_event("image", timeout=20.0)
    viewer.key("key F5 (slideshow of one video)", "F5")
    end = wait_frame(viewer, 0, lambda t: t >= 1.9, timeout=6.0)
    session.expect(end is not None, "the video did not play to its end")
    if end:
        again = None
        deadline = time.monotonic() + 4.0
        while again is None and time.monotonic() < deadline:
            again = next((frame for frame in video_frames(viewer) if frame[0] > end[0] and frame[1] < 0.5), None)
            time.sleep(0.01)
        session.expect(again is not None, "the single video did not play again with Repeat on")
        if again:
            note(session, "repeat: the video started again {:.0f} ms after its last frame".format((again[0] - end[0]) / 1e6))
    viewer.close()


def cpu_ms(pid):
    fields = Path("/proc/{}/stat".format(pid)).read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) * 1000 / os.sysconf("SC_CLK_TCK")


def status_kb(pid, key):
    for line in Path("/proc/{}/status".format(pid)).read_text().splitlines():
        if line.startswith(key):
            return int(line.split()[1])
    return None


def measure_part(session):
    """CPU time per frame and peak memory of the viewer while a 1080p video plays in a 1920x1080 window."""
    for video, panel in ((VIDEO, False), (VIDEO, True), (VIDEOS / "h264-2160p30.mp4", False)):
        viewer = session.start([str(video)])
        viewer.wait_event("image", timeout=20.0)
        if panel:
            viewer.open_panel()
        time.sleep(1.0)
        pid = helper_pid(viewer)
        seen = len(viewer.events)
        start_cpu, helper_cpu = cpu_ms(viewer.process.pid), cpu_ms(pid)
        time.sleep(7.0)
        frames = len(video_frames(viewer, seen))
        used, helper_used = cpu_ms(viewer.process.pid) - start_cpu, cpu_ms(pid) - helper_cpu
        note(session, "{} {}: {} frames in 7 s, viewer CPU {:.2f} ms per frame, helper CPU {:.2f} ms per frame, viewer peak RSS {} kB, helper peak RSS {} kB".format(
            video.name, "panel shown" if panel else "panel hidden", frames, used / max(frames, 1), helper_used / max(frames, 1),
            status_kb(viewer.process.pid, "VmHWM:"), status_kb(pid, "VmHWM:")))
        viewer.close()


def main():
    parser = argparse.ArgumentParser(description="Play videos in pixelview with simulated input.")
    parser.add_argument("binary")
    parser.add_argument("display")
    parser.add_argument("--out")
    parser.add_argument("--shots")
    parser.add_argument("--refresh", type=float, default=60.0)
    parser.add_argument("--only", action="append", help="run only this part, e.g. keys (may be given several times)")
    options = parser.parse_args()
    if not VIDEO.is_file():
        print("missing {}: run tests/make_videos.sh".format(VIDEO), file=sys.stderr)
        return 2
    parts = {
        "play": (play_part, keys_part, panel_part, end_part),
        "slideshow": (slideshow_part,),
        "save": (save_part,),
        "title": (title_part,),
        "window": (window_part,),
        "errors": (errors_part,),
        "delete": (delete_part,),
        "burst": (seek_burst_part,),
        "bar-cases": (bar_cases_part,),
        "trash-failure": (trash_failure_part,),
        "rotation": (rotation_part,),
        "slideshow-video": (slideshow_video_part,),
        "repeat": (repeat_part,),
        "measure": (measure_part,),
    }
    with tempfile.TemporaryDirectory() as work:
        session = VideoSession(options, work)
        session.notes = []
        try:
            for name, steps in parts.items():
                if options.only and name not in options.only:
                    continue
                for part in steps:
                    print("part", part.__name__, flush=True)
                    part(session)
        finally:
            if session.viewer:
                session.viewer.close()
            session.collect_steps()
        report(session, session.steps, options.refresh, options.out)
        for text in session.notes:
            print("note:", text)
        for text in session.problems:
            print("problem:", text)
    return 1 if session.problems else 0


if __name__ == "__main__":
    sys.exit(main())
