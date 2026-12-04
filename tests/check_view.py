"""Opens every test image in pixelview and checks on a screenshot that it is shown the right way up.

Usage: python3 tests/check_view.py BINARY DISPLAY [NAME_PART]
The display must be a test display (Xvfb), not a desktop someone works on.
"""

import csv
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import Image

import drive

IMAGES = Path(__file__).resolve().parent / "images"
CORNERS = (("top-left", (255, 0, 0)), ("top-right", (0, 255, 0)), ("bottom-left", (0, 0, 255)), ("bottom-right", (255, 255, 0)))
PANEL = (0x1E, 0x21, 0x27)
MEMORY_LIMIT = 1_000_000_000


def rows():
    with open(IMAGES / "manifest.tsv", encoding="utf-8", newline="") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def shown_rect(width, height, orientation, screen):
    """Where the fitted picture lies on the screen: left, top, scale."""
    if orientation >= 5:
        width, height = height, width
    scale = min(screen[0] / width, screen[1] / height)
    return (screen[0] - width * scale) / 2, (screen[1] - height * scale) / 2, scale, width, height


def corner_points(width, height):
    block = max(2, min(width, height) // 6)
    half = block // 2
    return [(half, half), (width - 1 - half, half), (half, height - 1 - half), (width - 1 - half, height - 1 - half)]


def nearest_pure(colour):
    return tuple(255 if value >= 128 else 0 for value in colour[:3])


def has_colour(shot, colour, box):
    region = shot.crop(box).convert("RGB")
    return colour in {pixel for _, pixel in region.getcolors(region.width * region.height)}


def check(row, binary, display, work):
    path = IMAGES / row["path"]
    config = tempfile.mkdtemp(dir=work)
    viewer = drive.Viewer(binary, [str(path)], display, config)
    problems = []
    try:
        width, height, orientation = int(row["width"]), int(row["height"]), int(row["orientation"])
        too_large = width * height * 4 > MEMORY_LIMIT
        expect_image = row["format"] != "none" and not too_large
        image = viewer.wait_event("image", timeout=8.0 if expect_image else 1.5)
        time.sleep(0.15)
        shot_path = str(Path(work) / "shot.png")
        viewer.screenshot(shot_path)
        with Image.open(shot_path) as shot:
            shot = shot.convert("RGB")
            screen = shot.size
            centre = (screen[0] // 2 - 300, screen[1] // 2 - 120, screen[0] // 2 + 300, screen[1] // 2 + 120)
            if not viewer.alive():
                return ["the viewer closed"]
            if too_large:
                if image:
                    problems.append("decoded without asking")
                if not has_colour(shot, PANEL, centre):
                    problems.append("no warning dialog in the middle of the window")
            elif row["format"] == "none" or (image is None and "cut-off" in row["path"]):
                if image:
                    problems.append("shown as an image")
                if not has_colour(shot, PANEL, centre):
                    problems.append("no message in the middle of the window")
            elif image is None:
                problems.append("no image was drawn")
            else:
                if (int(image["width"]), int(image["height"])) != (width, height):
                    problems.append("decoded size {}x{}".format(image["width"], image["height"]))
                left, top, scale, shown_w, shown_h = shown_rect(width, height, orientation, screen)
                if "gray" not in row["shown"].split(";")[0] and "cut-off" not in row["path"]:
                    for (place, colour), (x, y) in zip(CORNERS, corner_points(shown_w, shown_h)):
                        found = shot.getpixel((int(left + (x + 0.5) * scale), int(top + (y + 0.5) * scale)))
                        if nearest_pure(found) != colour:
                            problems.append("{} is {}, expected {}".format(place, found, colour))
                if left >= 2 and shot.getpixel((int(left) - 2, screen[1] // 2)) != (0, 0, 0):
                    problems.append("the area left of the image is not black")
    finally:
        viewer.close()
    return problems


def main():
    binary, display = sys.argv[1], sys.argv[2]
    part = sys.argv[3] if len(sys.argv) > 3 else ""
    subprocess.run([sys.executable, str(Path(__file__).with_name("make_images.py")), "--times"], check=True, timeout=60)
    failed = 0
    with tempfile.TemporaryDirectory() as work:
        for row in rows():
            if part not in row["path"]:
                continue
            if not (IMAGES / row["path"]).is_file():
                print("MISSING", row["path"])
                failed += 1
                continue
            problems = check(row, binary, display, work)
            print("ok  " if not problems else "FAIL", row["path"], "; ".join(problems))
            failed += bool(problems)
    print("{} failed".format(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
