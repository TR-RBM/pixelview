"""Second reader for the save tests: describes image files with Pillow, which shares no code with the image crate.

Usage: python3 -I tests/save_read.py FILE...
Prints key=value lines for each file and a line --- after each file.
"""

import hashlib
import sys

from PIL import Image, ImageOps, ImageSequence


def digest(data):
    return hashlib.sha256(data).hexdigest() if data else None


def describe(path):
    with Image.open(path) as image:
        exif = image.getexif()
        tags = getattr(image, "tag_v2", {})
        yield "format", image.format
        yield "size", f"{image.width}x{image.height}"
        yield "mode", image.mode
        yield "frames", getattr(image, "n_frames", 1)
        yield "loop", image.info.get("loop")
        yield "orientation", exif.get(274)
        yield "make", exif.get(271)
        yield "datetime", exif.get_ifd(0x8769).get(36867)
        yield "icc", digest(image.info.get("icc_profile"))
        yield "xmp", digest(image.info.get("xmp") or tags.get(700))
        yield "comment", image.info.get("comment")
        yield "dpi", image.info.get("dpi")
        yield "description", tags.get(270)
        yield "title", image.info.get("Title")
        if image.format == "ICO":
            for width, height in sorted(image.info["sizes"]):
                entry = image.ico.getimage((width, height)).convert("RGBA")
                yield f"entry{width}x{height}", entry.tobytes().hex()
            return
        shown = ImageOps.exif_transpose(image).convert("RGBA")
        yield "shown_size", f"{shown.width}x{shown.height}"
        yield "shown", shown.tobytes().hex()
        durations = []
        for index, frame in enumerate(ImageSequence.Iterator(image)):
            durations.append(frame.info.get("duration"))
            yield f"stored{index}", frame.convert("RGBA").tobytes().hex()
        yield "durations", durations


if __name__ == "__main__":
    for name in sys.argv[1:]:
        for key, value in describe(name):
            print(f"{key}={value}")
        print("---")
