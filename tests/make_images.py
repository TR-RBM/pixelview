#!/usr/bin/env python3
"""Write the test images of pixelview into tests/images/ and list them in manifest.tsv.

    tests/make_images.py            write all images, the manifest and folder-orders.tsv
    tests/make_images.py --check    read every listed file with a second reader
    tests/make_images.py --times    only set the modification times in images/folder/

Every picture carries a red block in the top-left corner, a green one top-right, a blue one
bottom-left, a yellow one bottom-right and the word TOP at the top edge. In a file with an
orientation tag the stored pixels are turned so that the marks are right after the tag is applied.
Files above 200 kB go to images/large/, which Git ignores. Git does not keep modification times:
run --times after a checkout before testing the sort order Date Modified.

Needs Python 3 with Pillow and numpy, and the programs avifenc, avifdec and magick.
"""

from __future__ import annotations

import argparse
import colorsys
import dataclasses
import functools
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from collections.abc import Iterable, Iterator
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
OUT = HERE / "images"
FONT = HERE.parent / "assets" / "fonts" / "mononoki-Bold.ttf"
LARGE_BYTES = 200_000
TOOL_TIMEOUT = 600

RED = (255, 0, 0)
GREEN = (0, 255, 0)
BLUE = (0, 0, 255)
YELLOW = (255, 255, 0)
WHITE = (255, 255, 255)
BLACK = (0, 0, 0)
MARKS = "red block top-left, green top-right, blue bottom-left, yellow bottom-right, TOP at the top edge"

CARD = (240, 180)
DELAYS_MS = [40, 80, 120, 160, 200, 300, 400, 500]
AVIF_TIME = "1700000000"
FOLDER_TIME = 1_704_067_200

FLIP = Image.Transpose
EXIF_UNDO = {
    1: None,
    2: FLIP.FLIP_LEFT_RIGHT,
    3: FLIP.ROTATE_180,
    4: FLIP.FLIP_TOP_BOTTOM,
    5: FLIP.TRANSPOSE,
    6: FLIP.ROTATE_90,
    7: FLIP.TRANSVERSE,
    8: FLIP.ROTATE_270,
}


@dataclasses.dataclass
class Row:
    """One line of manifest.tsv."""

    path: str
    format: str
    width: int
    height: int
    frames: int
    orientation: int
    delays_ms: str
    bytes: int
    shown: str


class Manifest:
    """Collects the written files and decides whether a file goes to large/."""

    def __init__(self, work: Path) -> None:
        self.work = work
        self.rows: list[Row] = []
        self._count = 0

    def scratch(self, suffix: str) -> Path:
        """Return a new path in the work folder."""
        self._count += 1
        return self.work / f"{self._count:04d}{suffix}"

    def add(self, made: Path, name: str, fmt: str, size: tuple[int, int], shown: str, *,
            frames: int = 1, orientation: int = 1, delays: Iterable[int] | None = None) -> Path:
        """Move `made` to its place under images/ and list it."""
        length = made.stat().st_size
        folder = Path(name).parent
        if length > LARGE_BYTES:
            folder = Path("large") / folder
        target = OUT / folder / Path(name).name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(made, target)
        os.chmod(target, 0o644)
        delay_text = ",".join(str(d) for d in delays) if delays else "-"
        self.rows.append(Row(target.relative_to(OUT).as_posix(), fmt, size[0], size[1], frames,
                             orientation, delay_text, length, shown))
        return target

    def write(self) -> None:
        """Write manifest.tsv, sorted by path."""
        fields = [f.name for f in dataclasses.fields(Row)]
        lines = ["\t".join(fields)]
        for row in sorted(self.rows, key=lambda r: r.path):
            lines.append("\t".join(str(getattr(row, name)) for name in fields))
        (OUT / "manifest.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")


def read_manifest() -> list[Row]:
    """Read manifest.tsv back."""
    lines = (OUT / "manifest.tsv").read_text(encoding="utf-8").splitlines()
    rows = []
    for line in lines[1:]:
        p, fmt, w, h, frames, orientation, delays, length, shown = line.split("\t")
        rows.append(Row(p, fmt, int(w), int(h), int(frames), int(orientation), delays, int(length), shown))
    return rows


def run(args: list[str]) -> str:
    """Run a program and return its standard output."""
    done = subprocess.run(args, check=True, timeout=TOOL_TIMEOUT, capture_output=True, text=True)
    return done.stdout


@functools.cache
def font(size: int) -> ImageFont.FreeTypeFont:
    """The Mononoki font the project embeds, so that no installed font is needed."""
    return ImageFont.truetype(str(FONT), size)


def block_size(w: int, h: int) -> int:
    """Edge length of the corner blocks."""
    return max(2, min(w, h) // 6)


def top_marks(draw: ImageDraw.ImageDraw, w: int, b: int, left, right, text, outline) -> None:
    """Draw the two upper blocks and the word TOP into the rows 0 to b."""
    draw.rectangle((0, 0, b - 1, b - 1), fill=left)
    draw.rectangle((w - b, 0, w - 1, b - 1), fill=right)
    size = max(5, min(b, (w - 2 * b) // 2))
    draw.text((w / 2, b / 2), "TOP", font=font(size), fill=text, anchor="mm",
              stroke_width=max(1, size // 12), stroke_fill=outline)


def bottom_marks(draw: ImageDraw.ImageDraw, w: int, b: int, y0: int, left, right) -> None:
    """Draw the two lower blocks into the rows y0 to y0 + b."""
    draw.rectangle((0, y0, b - 1, y0 + b - 1), fill=left)
    draw.rectangle((w - b, y0, w - 1, y0 + b - 1), fill=right)


def centre_text(draw: ImageDraw.ImageDraw, w: int, h: int, words: str, fill, outline) -> None:
    """Draw a frame number or a file name as large as the picture allows."""
    size = max(5, min(int(h * 0.55), int(w * 0.85 / (0.6 * len(words)))))
    draw.text((w / 2, h * 0.55), words, font=font(size), fill=fill, anchor="mm",
              stroke_width=max(1, size // 14), stroke_fill=outline)


def gradient(w: int, h: int, hue: float) -> np.ndarray:
    """A soft diagonal gradient from a dark to a light tone of one hue."""
    x = np.linspace(0.0, 1.0, w, dtype=np.float32)[None, :]
    y = np.linspace(0.0, 1.0, h, dtype=np.float32)[:, None]
    t = ((x + y) / 2)[:, :, None]
    dark = np.array(colorsys.hsv_to_rgb(hue, 0.55, 0.30), np.float32) * 255
    light = np.array(colorsys.hsv_to_rgb(hue, 0.25, 0.85), np.float32) * 255
    return np.rint(dark * (1 - t) + light * t).astype(np.uint8)


def card(w: int, h: int, *, words: str | None = None, hue: float = 0.6, rainbow: bool = False) -> Image.Image:
    """An opaque RGB picture with the marks and, if given, a frame number or a name."""
    pixels = gradient(w, h, hue)
    if rainbow:
        band = slice(h - block_size(w, h) - max(2, h // 8), h - block_size(w, h))
        for x in range(w):
            pixels[band, x] = [round(c * 255) for c in colorsys.hsv_to_rgb(x / w, 1.0, 1.0)]
    im = Image.fromarray(pixels, "RGB")
    draw = ImageDraw.Draw(im)
    b = block_size(w, h)
    top_marks(draw, w, b, RED, GREEN, WHITE, BLACK)
    bottom_marks(draw, w, b, h - b, BLUE, YELLOW)
    if words:
        centre_text(draw, w, h, words, WHITE, BLACK)
    return im


def alpha_card(w: int, h: int, *, words: str | None = None, hue: float = 0.6, clear: bool = False) -> Image.Image:
    """An RGBA picture: alpha rises from 0 at the left to 255 at the right, with two holes of alpha 0.

    The marks and the words are opaque. With `clear` the whole background has alpha 0 instead.
    """
    im = card(w, h, words=words, hue=hue).convert("RGBA")
    if clear:
        alpha = Image.new("L", (w, h), 0)
    else:
        ramp = np.rint(np.linspace(0.0, 255.0, w)).astype(np.uint8)
        alpha = Image.fromarray(np.broadcast_to(ramp, (h, w)).copy(), "L")
    draw = ImageDraw.Draw(alpha)
    if not clear:
        r = h // 7
        draw.ellipse((w * 0.78 - r, h * 0.36 - r, w * 0.78 + r, h * 0.36 + r), fill=0)
        draw.rectangle((w * 0.62, h * 0.70, w * 0.92, h * 0.80), fill=0)
    b = block_size(w, h)
    top_marks(draw, w, b, 255, 255, 255, 255)
    bottom_marks(draw, w, b, h - b, 255, 255)
    if words:
        centre_text(draw, w, h, words, 255, 255)
    im.putalpha(alpha)
    return im


def frames(w: int, h: int, count: int, maker=card, **options) -> list[Image.Image]:
    """The frames of an animation: frame n shows the number n, counted from 1."""
    return [maker(w, h, words=str(n + 1), hue=n / count, **options) for n in range(count)]


def tiff_ifd(entries: list[tuple[int, int, object]], order: str, offset: int) -> bytes:
    """Build one TIFF directory that starts at `offset`; values over 4 bytes follow it.

    An entry is (tag, type, value): type 2 takes bytes with the closing NUL, 3 and 4 take a list of
    integers, 5 takes a list of (numerator, denominator), 7 takes bytes.
    """
    packers = {3: "H", 4: "I"}
    head = struct.pack(order + "H", len(entries))
    extra = b""
    extra_at = offset + 2 + 12 * len(entries) + 4
    for tag, kind, value in sorted(entries):
        if kind in (2, 7):
            data, count = bytes(value), len(value)
        elif kind == 5:
            data = b"".join(struct.pack(order + "II", n, d) for n, d in value)
            count = len(value)
        else:
            data = b"".join(struct.pack(order + packers[kind], v) for v in value)
            count = len(value)
        if len(data) <= 4:
            field = data.ljust(4, b"\0")
        else:
            field = struct.pack(order + "I", extra_at + len(extra))
            extra += data + b"\0" * (len(data) % 2)
        head += struct.pack(order + "HHI", tag, kind, count) + field
    return head + struct.pack(order + "I", 0) + extra


def exif_tiff(orientation: int, order: str = ">", *, phone: bool = False) -> bytes:
    """An EXIF block as a TIFF structure in big-endian (">") or little-endian ("<") byte order.

    With `phone` it holds the tags a phone camera writes, with an Exif sub-directory.
    """
    magic = b"MM\x00\x2a" if order == ">" else b"II\x2a\x00"
    head = magic + struct.pack(order + "I", 8)
    entries: list[tuple[int, int, object]] = [(0x0112, 3, [orientation])]
    if not phone:
        return head + tiff_ifd(entries, order, 8)
    entries += [
        (0x010F, 2, b"pixelview\0"),
        (0x0110, 2, b"Test Phone 1\0"),
        (0x011A, 5, [(72, 1)]),
        (0x011B, 5, [(72, 1)]),
        (0x0128, 3, [2]),
        (0x0131, 2, b"make_images.py\0"),
        (0x0132, 2, b"2024:01:01 12:00:00\0"),
    ]
    sub_at = 8 + len(tiff_ifd(entries + [(0x8769, 4, [0])], order, 8))
    sub = tiff_ifd([
        (0x9000, 7, b"0232"),
        (0x9003, 2, b"2024:01:01 12:00:00\0"),
        (0xA001, 3, [1]),
    ], order, sub_at)
    return head + tiff_ifd(entries + [(0x8769, 4, [sub_at])], order, 8) + sub


def jpeg_exif(orientation: int, order: str = ">", *, phone: bool = False) -> bytes:
    """The EXIF block in the form a JPEG APP1 segment holds."""
    return b"Exif\0\0" + exif_tiff(orientation, order, phone=phone)


def stored_for_exif(shown: Image.Image, orientation: int) -> Image.Image:
    """The pixels to store so that EXIF `orientation` shows `shown`."""
    undo = EXIF_UNDO[orientation]
    return shown if undo is None else shown.transpose(undo)


def exif_apply(stored: np.ndarray, orientation: int) -> np.ndarray:
    """Turn stored pixels into shown pixels as the EXIF orientation says."""
    if orientation == 2:
        return stored[:, ::-1]
    if orientation == 3:
        return stored[::-1, ::-1]
    if orientation == 4:
        return stored[::-1]
    if orientation == 5:
        return stored.swapaxes(0, 1)
    if orientation == 6:
        return np.rot90(stored, -1)
    if orientation == 7:
        return stored[::-1, ::-1].swapaxes(0, 1)
    if orientation == 8:
        return np.rot90(stored, 1)
    return stored


def container_apply(stored: np.ndarray, angle: int, axis: int | None) -> np.ndarray:
    """Turn stored pixels into shown pixels as irot and imir say.

    irot turns anti-clockwise by angle * 90 degrees; then imir with axis 0 exchanges top and
    bottom, with axis 1 left and right.
    """
    shown = np.rot90(stored, angle)
    if axis == 0:
        shown = shown[::-1]
    elif axis == 1:
        shown = shown[:, ::-1]
    return shown


def container_orientation(angle: int, axis: int | None) -> int:
    """The EXIF orientation that does the same as irot `angle` followed by imir `axis`."""
    probe = np.arange(6).reshape(2, 3)
    shown = container_apply(probe, angle, axis)
    for orientation in range(1, 9):
        candidate = exif_apply(probe, orientation)
        if candidate.shape == shown.shape and np.array_equal(candidate, shown):
            return orientation
    raise ValueError(f"no EXIF orientation for irot {angle}, imir {axis}")


def stored_for_container(shown: Image.Image, angle: int, axis: int | None) -> Image.Image:
    """The pixels to store so that irot `angle` followed by imir `axis` shows `shown`."""
    stored = shown
    if axis == 0:
        stored = stored.transpose(FLIP.FLIP_TOP_BOTTOM)
    elif axis == 1:
        stored = stored.transpose(FLIP.FLIP_LEFT_RIGHT)
    for _ in range(angle):
        stored = stored.transpose(FLIP.ROTATE_270)
    return stored


def write_png(path: Path, width: int, height: int, bit_depth: int, colour_type: int,
              rows: Iterable[bytes], palette: bytes | None = None) -> None:
    """Write a PNG row by row, for the kinds Pillow cannot write or that do not fit in memory.

    A row of zeros is stored as it is, every other row as its difference to the row above (PNG filter
    Up), so that long runs of equal rows cost almost nothing.
    """
    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    packer = zlib.compressobj(9)
    with open(path, "wb") as out:
        out.write(b"\x89PNG\r\n\x1a\n")
        out.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, bit_depth, colour_type, 0, 0, 0)))
        if palette is not None:
            out.write(chunk(b"PLTE", palette))
        pending = bytearray()
        above = b""
        zeros = b""
        for row in rows:
            zeros = zeros or bytes(len(row))
            if row == zeros:
                line = b"\0" + row
            else:
                line = b"\2" + (np.frombuffer(row, np.uint8) - np.frombuffer(above or zeros, np.uint8)).tobytes()
            above = row
            pending += packer.compress(line)
            if len(pending) >= 1 << 16:
                out.write(chunk(b"IDAT", bytes(pending)))
                pending.clear()
        pending += packer.flush()
        out.write(chunk(b"IDAT", bytes(pending)))
        out.write(chunk(b"IEND", b""))


def deep(im: Image.Image) -> np.ndarray:
    """A 16-bit version of an RGB picture with a grey ramp of 65536 steps across its middle."""
    wide = np.asarray(im).astype(np.uint16) * 257
    h, w = wide.shape[:2]
    ramp = np.rint(np.linspace(0.0, 65535.0, w)).astype(np.uint16)
    wide[h * 2 // 5:h * 3 // 5] = ramp[None, :, None]
    return wide


def write_png16(path: Path, pixels: np.ndarray) -> None:
    """Write 16-bit RGB pixels as a PNG."""
    h, w = pixels.shape[:2]
    big = pixels.astype(">u2")
    write_png(path, w, h, 16, 2, (big[y].tobytes() for y in range(h)))


def write_tiff16(path: Path, pixels: np.ndarray) -> None:
    """Write 16-bit RGB pixels as an uncompressed little-endian TIFF."""
    h, w = pixels.shape[:2]
    data = pixels.astype("<u2").tobytes()
    entries = [
        (256, 4, [w]), (257, 4, [h]), (258, 3, [16, 16, 16]), (259, 3, [1]), (262, 3, [2]),
        (273, 4, [0]), (277, 3, [3]), (278, 4, [h]), (279, 4, [len(data)]), (284, 3, [1]),
    ]
    data_at = 8 + len(tiff_ifd(entries, "<", 8))
    entries[5] = (273, 4, [data_at])
    path.write_bytes(b"II\x2a\x00" + struct.pack("<I", 8) + tiff_ifd(entries, "<", 8) + data)


def avifenc(out: Path, inputs: list[Path], options: list[str], durations: list[int] | None = None,
            timescale: int = 1000) -> None:
    """Encode PNG files to one AVIF; with `durations` (in timescale units) to an image sequence."""
    args = ["avifenc", "-j", "1", "-s", "6", *options]
    if durations is None:
        args += [str(p) for p in inputs]
    else:
        args += ["--timescale", str(timescale), "--creation-time", AVIF_TIME, "--modification-time", AVIF_TIME]
        for duration, path in zip(durations, inputs, strict=True):
            args += ["--duration", str(duration), str(path)]
    run([*args, str(out)])


def save_all(path: Path, images: list[Image.Image], **options) -> None:
    """Save an animation with Pillow."""
    images[0].save(path, save_all=True, append_images=images[1:], **options)


def make_jpeg(m: Manifest) -> None:
    w, h = CARD
    shown = card(w, h)
    made = m.scratch(".jpg")
    shown.save(made, quality=90, subsampling="4:2:0", exif=jpeg_exif(1, phone=True))
    m.add(made, "jpeg-baseline.jpg", "JPEG", (w, h), f"{MARKS}; baseline, 4:2:0, EXIF orientation 1")
    made = m.scratch(".jpeg")
    shown.save(made, "JPEG", quality=90, subsampling="4:4:4", progressive=True)
    m.add(made, "jpeg-progressive.jpeg", "JPEG", (w, h), f"{MARKS}; progressive, 4:4:4")
    made = m.scratch(".jpg")
    shown.convert("L").save(made, quality=90)
    m.add(made, "jpeg-gray.jpg", "JPEG", (w, h), "grayscale; blocks as shades of gray, TOP at the top edge")
    made = m.scratch(".jpg")
    shown.save(made, quality=90)
    no_exif = m.add(made, "jpeg-no-exif.jpg", "JPEG", (w, h), f"{MARKS}; no EXIF block")
    for orientation in range(1, 9):
        stored = stored_for_exif(shown, orientation)
        made = m.scratch(".jpg")
        stored.save(made, quality=90, exif=jpeg_exif(orientation))
        m.add(made, f"jpeg-orientation-{orientation}.jpg", "JPEG", stored.size,
              f"{MARKS}; {w} x {h} after the tag is applied, the same picture for all 8 orientations",
              orientation=orientation)
    for name, order in (("big", ">"), ("little", "<")):
        stored = stored_for_exif(shown, 6)
        made = m.scratch(".jpg")
        stored.save(made, quality=90, exif=jpeg_exif(6, order, phone=True))
        m.add(made, f"jpeg-exif-{name}-endian.jpg", "JPEG", stored.size,
              f"{MARKS}; {w} x {h} after the tag is applied; EXIF in {name}-endian byte order",
              orientation=6)
    whole = no_exif.read_bytes()
    made = m.scratch(".jpg")
    made.write_bytes(whole[:len(whole) // 2])
    m.add(made, "jpeg-cut-off.jpg", "JPEG", (w, h),
          "the first half of jpeg-no-exif.jpg: an error with the file name and the reason, or the upper part of the picture")


def make_png(m: Manifest) -> None:
    w, h = CARD
    shown = card(w, h)
    made = m.scratch(".png")
    shown.save(made)
    m.add(made, "png-opaque.png", "PNG", (w, h), f"{MARKS}; 8-bit RGB")
    made = m.scratch(".png")
    alpha_card(w, h).save(made)
    m.add(made, "png-alpha.png", "PNG", (w, h),
          f"{MARKS}; alpha rises from 0 at the left edge to 255 at the right edge, a round and a "
          "rectangular hole with alpha 0 at the right, marks opaque")
    made = m.scratch(".png")
    write_png16(made, deep(shown))
    m.add(made, "png-16bit.png", "PNG", (w, h), f"{MARKS}; 16-bit RGB, a grey ramp from black to white across the middle")
    made = m.scratch(".png")
    shown.convert("L").save(made)
    m.add(made, "png-gray.png", "PNG", (w, h), "8-bit grayscale; blocks as shades of gray, TOP at the top edge")
    made = m.scratch(".png")
    shown.quantize(64, dither=Image.Dither.NONE).save(made)
    m.add(made, "png-palette.png", "PNG", (w, h), f"{MARKS}; palette with 64 colours")
    stored = stored_for_exif(shown, 6)
    made = m.scratch(".png")
    stored.save(made, exif=exif_tiff(6))
    m.add(made, "png-exif-6.png", "PNG", stored.size, f"{MARKS}; {w} x {h} after the tag in the eXIf chunk is applied",
          orientation=6)


def gif_frame(im: Image.Image) -> Image.Image:
    """Reduce an RGBA frame to a palette with index 255 as the transparent colour."""
    reduced = im.convert("RGB").quantize(255, dither=Image.Dither.NONE)
    reduced.paste(255, mask=im.getchannel("A").point(lambda a: 255 if a < 128 else 0))
    return reduced


def make_gif(m: Manifest) -> None:
    w, h = CARD
    count = len(DELAYS_MS)
    made = m.scratch(".gif")
    card(w, h).save(made)
    m.add(made, "gif-still.gif", "GIF", (w, h), f"{MARKS}; one frame")
    made = m.scratch(".gif")
    save_all(made, frames(w, h, count), duration=DELAYS_MS, loop=0)
    m.add(made, "gif-animated.gif", "GIF", (w, h), f"{MARKS}; frame n shows the number n (1 to {count}), endless loop",
          frames=count, delays=DELAYS_MS)
    made = m.scratch(".gif")
    clear = [gif_frame(f) for f in frames(w, h, count, alpha_card, clear=True)]
    save_all(made, clear, duration=DELAYS_MS, loop=0, transparency=255, disposal=2)
    m.add(made, "gif-animated-transparent.gif", "GIF", (w, h),
          f"{MARKS}; frame n shows the number n (1 to {count}); only the marks and the number are opaque, "
          "no rest of an earlier number stays visible", frames=count, delays=DELAYS_MS)


def make_webp(m: Manifest) -> None:
    w, h = CARD
    count = len(DELAYS_MS)
    shown = card(w, h)
    numbered = f"{MARKS}; frame n shows the number n (1 to {count}), endless loop"
    holes = "alpha rises from 0 at the left edge to 255 at the right edge, two holes with alpha 0, marks opaque"
    made = m.scratch(".webp")
    shown.save(made, quality=80)
    m.add(made, "webp-lossy.webp", "WebP", (w, h), f"{MARKS}; lossy")
    made = m.scratch(".webp")
    shown.save(made, lossless=True)
    m.add(made, "webp-lossless.webp", "WebP", (w, h), f"{MARKS}; lossless")
    made = m.scratch(".webp")
    alpha_card(w, h).save(made, lossless=True)
    m.add(made, "webp-lossless-alpha.webp", "WebP", (w, h), f"{MARKS}; lossless; {holes}")
    made = m.scratch(".webp")
    alpha_card(w, h).save(made, quality=80)
    m.add(made, "webp-lossy-alpha.webp", "WebP", (w, h), f"{MARKS}; lossy; {holes}")
    stored = stored_for_exif(shown, 6)
    made = m.scratch(".webp")
    stored.save(made, quality=80, exif=jpeg_exif(6))
    m.add(made, "webp-exif-6.webp", "WebP", stored.size, f"{MARKS}; {w} x {h} after the EXIF tag is applied; lossy",
          orientation=6)
    made = m.scratch(".webp")
    save_all(made, frames(w, h, count), duration=DELAYS_MS, loop=0, quality=80)
    m.add(made, "webp-animated-lossy.webp", "WebP", (w, h), f"{numbered}; lossy", frames=count, delays=DELAYS_MS)
    made = m.scratch(".webp")
    save_all(made, frames(w, h, count), duration=DELAYS_MS, loop=0, lossless=True)
    m.add(made, "webp-animated-lossless.webp", "WebP", (w, h), f"{numbered}; lossless", frames=count, delays=DELAYS_MS)
    made = m.scratch(".webp")
    save_all(made, frames(w, h, count, alpha_card), duration=DELAYS_MS, loop=0, lossless=True)
    m.add(made, "webp-animated-alpha.webp", "WebP", (w, h), f"{numbered}; lossless; {holes}",
          frames=count, delays=DELAYS_MS)


def make_bmp_tiff_ico(m: Manifest) -> None:
    w, h = CARD
    shown = card(w, h)
    made = m.scratch(".bmp")
    shown.save(made)
    m.add(made, "bmp-24bit.bmp", "BMP", (w, h), f"{MARKS}; 24 bits per pixel")
    made = m.scratch(".bmp")
    shown.quantize(64, dither=Image.Dither.NONE).save(made)
    m.add(made, "bmp-palette.bmp", "BMP", (w, h), f"{MARKS}; palette, 8 bits per pixel")
    made = m.scratch(".tif")
    shown.save(made, compression="raw")
    m.add(made, "tiff-rgb.tif", "TIFF", (w, h), f"{MARKS}; 8-bit RGB, uncompressed")
    made = m.scratch(".tiff")
    shown.save(made, compression="tiff_lzw")
    m.add(made, "tiff-lzw.tiff", "TIFF", (w, h), f"{MARKS}; 8-bit RGB, LZW")
    small = card(160, 120)
    made = m.scratch(".tiff")
    write_tiff16(made, deep(small))
    m.add(made, "tiff-16bit.tiff", "TIFF", small.size,
          f"{MARKS}; 16-bit RGB, a grey ramp from black to white across the middle")
    stored = stored_for_exif(shown, 6)
    made = m.scratch(".tif")
    stored.save(made, compression="tiff_lzw", tiffinfo={274: 6})
    m.add(made, "tiff-orientation-6.tif", "TIFF", stored.size,
          f"{MARKS}; {w} x {h} after the TIFF orientation tag is applied", orientation=6)
    sizes = [16, 32, 48, 64, 128, 256]
    icons = [card(s, s, hue=0.6).convert("RGBA") for s in sizes]
    made = m.scratch(".ico")
    icons[-1].save(made, sizes=[(s, s) for s in sizes], append_images=icons[:-1])
    m.add(made, "ico-multi-size.ico", "ICO", (256, 256),
          f"{MARKS}; holds the sizes 16, 32, 48, 64, 128 and 256, the largest one is 256 x 256")


def make_avif(m: Manifest) -> None:
    w, h = CARD
    count = len(DELAYS_MS)
    shown = card(w, h)
    source = m.scratch(".png")
    shown.save(source)

    made = m.scratch(".avif")
    avifenc(made, [source], ["-q", "70", "-y", "420"])
    m.add(made, "avif-still.avif", "AVIF", (w, h), f"{MARKS}; 8 bit, 4:2:0")

    alpha_source = m.scratch(".png")
    alpha_card(w, h).save(alpha_source)
    made = m.scratch(".avif")
    avifenc(made, [alpha_source], ["-q", "70", "--qalpha", "90", "-y", "444"])
    m.add(made, "avif-alpha.avif", "AVIF", (w, h),
          f"{MARKS}; 8 bit, 4:4:4; alpha rises from 0 at the left edge to 255 at the right edge, two holes "
          "with alpha 0, marks opaque")

    deep_source = m.scratch(".png")
    write_png16(deep_source, deep(shown))
    made = m.scratch(".avif")
    avifenc(made, [deep_source], ["-q", "80", "-y", "444", "-d", "10"])
    m.add(made, "avif-10bit.avif", "AVIF", (w, h), f"{MARKS}; 10 bit, 4:4:4, a grey ramp across the middle")

    for angle, axis in ((1, None), (2, None), (3, None), (0, 0), (0, 1), (1, 0), (1, 1)):
        stored = stored_for_container(shown, angle, axis)
        turned = m.scratch(".png")
        stored.save(turned)
        options = ["-q", "70", "-y", "420"]
        name = "avif"
        tags = []
        if angle:
            options += ["--irot", str(angle)]
            name += f"-irot-{angle}"
            tags.append(f"irot {angle}")
        if axis is not None:
            options += ["--imir", str(axis)]
            name += f"-imir-{axis}"
            tags.append(f"imir {axis}")
        made = m.scratch(".avif")
        avifenc(made, [turned], options)
        m.add(made, f"{name}.avif", "AVIF", stored.size,
              f"{MARKS}; {w} x {h} after the container transform ({', '.join(tags)}) is applied",
              orientation=container_orientation(angle, axis))

    stored = stored_for_exif(shown, 6)
    turned = m.scratch(".png")
    stored.save(turned)
    payload = m.scratch(".exif")
    payload.write_bytes(exif_tiff(6, phone=True))
    made = m.scratch(".avif")
    avifenc(made, [turned], ["-q", "70", "-y", "420", "--exif", str(payload)])
    m.add(made, "avif-exif-6.avif", "AVIF", stored.size,
          f"{MARKS}; {w} x {h} after the tag is applied; Exif item with orientation 6, and the same turn "
          "as irot 3, as avifenc writes it", orientation=6)
    stored = stored_for_container(shown, 1, None)
    turned = m.scratch(".png")
    stored.save(turned)
    payload = m.scratch(".exif")
    payload.write_bytes(exif_tiff(1, "<"))
    made = m.scratch(".avif")
    avifenc(made, [turned], ["-q", "70", "-y", "420", "--exif", str(payload), "--irot", "1"])
    m.add(made, "avif-exif-1-irot-1.avif", "AVIF", stored.size,
          f"{MARKS}; {w} x {h} after irot 1 is applied; Exif item with orientation 1 and irot 1, as avifenc "
          "writes a turned JPEG, so a reader that takes the EXIF tag first shows it turned",
          orientation=container_orientation(1, None))

    sources = []
    for frame in frames(w, h, count):
        sources.append(m.scratch(".png"))
        frame.save(sources[-1])
    made = m.scratch(".avif")
    avifenc(made, sources, ["-q", "70", "-y", "420"], DELAYS_MS)
    m.add(made, "avif-animated.avif", "AVIF", (w, h),
          f"{MARKS}; frame n shows the number n (1 to {count}), endless loop; 8 bit, 4:2:0",
          frames=count, delays=DELAYS_MS)
    sources = []
    for frame in frames(w, h, count, alpha_card):
        sources.append(m.scratch(".png"))
        frame.save(sources[-1])
    made = m.scratch(".avif")
    avifenc(made, sources, ["-q", "70", "--qalpha", "90", "-y", "444"], DELAYS_MS)
    m.add(made, "avif-animated-alpha.avif", "AVIF", (w, h),
          f"{MARKS}; frame n shows the number n (1 to {count}), endless loop; 8 bit, 4:4:4; alpha rises from 0 "
          "at the left edge to 255 at the right edge, two holes with alpha 0, marks opaque",
          frames=count, delays=DELAYS_MS)


AVIF_KINDS = [
    ("420-8-full-bt601", (96, 72), False, 1000, [100, 200, 300]),
    ("420-8-limited-bt709", (96, 72), False, 1000, [100, 200, 300]),
    ("420-8-full-bt601-odd", (65, 49), False, 1000, [100, 200, 300]),
    ("420-8-full-bt601-timescale30", (96, 72), False, 30, [1, 2, 3]),
    ("420-10-limited-bt601-alpha", (96, 72), True, 1000, [100, 200, 300]),
    ("420-12-limited-bt2020", (96, 72), False, 1000, [100, 200, 300]),
    ("422-8-limited-bt709", (96, 72), False, 1000, [100, 200, 300]),
    ("422-10-full-bt601-odd", (65, 49), False, 1000, [100, 200, 300]),
    ("444-8-full-bt709-alpha", (96, 72), True, 1000, [100, 200, 300]),
    ("444-10-full-bt2020", (96, 72), False, 1000, [100, 200, 300]),
    ("444-12-limited-bt709-alpha", (96, 72), True, 1000, [100, 200, 300]),
    ("444-8-full-identity", (96, 72), False, 1000, [100, 200, 300]),
    ("444-8-full-ycgco", (96, 72), False, 1000, [100, 200, 300]),
    ("400-8-full-bt601", (96, 72), False, 1000, [100, 200, 300]),
    ("400-10-limited-bt601", (96, 72), False, 1000, [100, 200, 300]),
    ("420-8-full-unspecified", (96, 72), False, 1000, [100, 200, 300]),
]
MATRIX_CODES = {"bt709": 1, "bt601": 6, "bt2020": 9, "identity": 0, "ycgco": 8, "unspecified": 2}


def make_avif_kinds(m: Manifest) -> None:
    """Short image sequences in the pixel layouts, bit depths, ranges and matrices a decoder must convert."""
    for name, (w, h), with_alpha, timescale, durations in AVIF_KINDS:
        layout, depth, value_range, matrix = name.split("-")[:4]
        maker = alpha_card if with_alpha else functools.partial(card, rainbow=True)
        sources = []
        for frame in frames(w, h, len(durations), maker):
            sources.append(m.scratch(".png"))
            frame.save(sources[-1])
        options = ["-q", "85", "--qalpha", "90", "-y", layout, "-d", depth, "-r", value_range,
                   "--cicp", f"1/13/{MATRIX_CODES[matrix]}"]
        made = m.scratch(".avif")
        avifenc(made, sources, options, durations, timescale)
        delays = [round(d * 1000 / timescale) for d in durations]
        colours = "shades of gray" if layout == "400" else MARKS
        m.add(made, f"avif-kinds/{name}.avif", "AVIF", (w, h),
              f"{colours}; frame n shows the number n (1 to {len(durations)}); {layout[0]}:{layout[1]}:{layout[2]}, "
              f"{depth} bit, {value_range} range, matrix {matrix}" + (", with alpha" if with_alpha else ""),
              frames=len(durations), delays=delays)


def fractal(rng: np.random.Generator, w: int, h: int, first: float, last: float, gain: float) -> np.ndarray:
    """Value noise in 0..1: random grids with periods from `first` halving down to `last` pixels."""
    total = np.zeros((h, w), np.float32)
    weight = 0.0
    amplitude = 1.0
    period = first
    while period >= last:
        grid = rng.random((math.ceil(h / period) + 3, math.ceil(w / period) + 3), dtype=np.float32)
        layer = Image.fromarray(grid, "F").resize((w, h), Image.Resampling.BICUBIC,
                                                  box=(1, 1, 1 + w / period, 1 + h / period))
        total += amplitude * np.asarray(layer)
        weight += amplitude
        amplitude *= gain
        period /= 2
    return total / weight


PHOTO_NOISE = 2.75
PHOTO_QUALITY = 95


def photo(w: int, h: int, seed: int) -> Image.Image:
    """A picture with the statistics of a photo: smooth gradients, texture, hard edges and fine noise."""
    rng = np.random.default_rng(seed)
    side = max(w, h)
    luma = fractal(rng, w, h, side / 3, 4, 0.6)
    tint = fractal(rng, w, h, side / 2, side / 16, 0.5) - 0.5
    down = np.linspace(0.0, 1.0, h, dtype=np.float32)[:, None]
    pixels = np.empty((h, w, 3), np.uint8)
    mix = [(0.15, 0.75, 0.25, -0.20), (0.20, 0.70, 0.05, 0.05), (0.30, 0.55, -0.20, 0.25)]
    for channel, (base, by_luma, by_height, by_tint) in enumerate(mix):
        plane = (base + by_luma * luma + by_height * down + by_tint * tint) * 255
        pixels[:, :, channel] = np.clip(plane, 0, 255).astype(np.uint8)
    del luma, tint
    im = Image.fromarray(pixels, "RGB")
    draw = ImageDraw.Draw(im)
    unit = min(w, h)
    for _ in range(8):
        x, y = rng.random() * w, (0.25 + 0.6 * rng.random()) * h
        a, b = (0.03 + 0.12 * rng.random()) * unit, (0.03 + 0.12 * rng.random()) * unit
        colour = tuple(int(c) for c in rng.integers(20, 236, 3))
        if rng.random() < 0.5:
            draw.rectangle((x, y, x + a, y + b), fill=colour)
        else:
            draw.ellipse((x, y, x + a, y + b), fill=colour)
    for _ in range(8):
        ends = [float(v) for v in rng.random(4) * (w, h, w, h)]
        draw.line(ends, fill=tuple(int(c) for c in rng.integers(0, 256, 3)), width=max(1, unit // 300))
    b = block_size(w, h)
    top_marks(draw, w, b, RED, GREEN, WHITE, BLACK)
    bottom_marks(draw, w, b, h - b, BLUE, YELLOW)
    pixels = np.asarray(im).copy()
    step = 256
    for y in range(0, h, step):
        part = pixels[y:y + step].astype(np.float32)
        part += rng.normal(0.0, PHOTO_NOISE, part.shape).astype(np.float32)
        pixels[y:y + step] = np.clip(np.rint(part), 0, 255).astype(np.uint8)
    return Image.fromarray(pixels, "RGB")


PHOTO_SIZES = [(80, 60), (160, 120), (320, 240), (1280, 720), (1920, 1080), (4000, 3000), (8160, 6120)]
PHOTO_PNG_SIZES = [(320, 240), (1920, 1080), (4000, 3000)]
PHOTO_AVIF_SIZE = (4000, 3000)


def make_photos(m: Manifest) -> None:
    """The size series for time and memory measurements."""
    content = "photo-like content (gradients, texture, edges, fine noise)"
    seed = 100
    for landscape in PHOTO_SIZES:
        for w, h in (landscape, landscape[::-1]):
            seed += 1
            im = photo(w, h, seed)
            made = m.scratch(".jpg")
            im.save(made, quality=PHOTO_QUALITY, subsampling="4:2:0")
            m.add(made, f"photo-{w}x{h}.jpg", "JPEG", (w, h), f"{MARKS}; {content}")
            if landscape in PHOTO_PNG_SIZES:
                made = m.scratch(".png")
                im.save(made)
                lossless = m.add(made, f"photo-{w}x{h}.png", "PNG", (w, h), f"{MARKS}; {content}")
                if (w, h) == PHOTO_AVIF_SIZE:
                    made = m.scratch(".avif")
                    avifenc(made, [lossless], ["-q", "70", "-y", "420"])
                    m.add(made, f"photo-{w}x{h}.avif", "AVIF", (w, h), f"{MARKS}; {content}")
            del im
    shown = photo(3000, 4000, 99)
    stored = stored_for_exif(shown, 6)
    made = m.scratch(".jpg")
    stored.save(made, quality=PHOTO_QUALITY, subsampling="4:2:0", exif=jpeg_exif(6, "<", phone=True))
    m.add(made, "photo-4000x3000-exif6.jpg", "JPEG", stored.size,
          f"{MARKS}; 3000 x 4000 after the tag is applied, a portrait photo stored as landscape as phones "
          f"write it; {content}", orientation=6)


HUGE_PALETTE = [(96, 104, 120), RED, GREEN, BLUE, YELLOW, WHITE, BLACK]


def huge_rows(w: int, h: int) -> Iterator[bytes]:
    """The rows of a one-colour picture with the marks, at 4 bits per pixel."""
    b = block_size(w, h)

    def pack(band: Image.Image) -> list[bytes]:
        index = np.asarray(band)
        packed = (index[:, 0::2] << 4) | index[:, 1::2]
        return [row.tobytes() for row in packed]

    top = Image.new("P", (w, b), 0)
    top_marks(ImageDraw.Draw(top), w, b, 1, 2, 5, 6)
    yield from pack(top)
    del top
    plain = bytes(w // 2)
    for _ in range(h - 2 * b):
        yield plain
    bottom = Image.new("P", (w, b), 0)
    bottom_marks(ImageDraw.Draw(bottom), w, b, 0, 3, 4)
    yield from pack(bottom)


def make_huge(m: Manifest) -> None:
    """Pictures on both sides of the limit of 10^9 bytes for the decoded pixels at 4 bytes per pixel."""
    palette = bytes(v for colour in HUGE_PALETTE for v in colour)
    for name, (w, h) in (("limit-above", (20000, 16000)), ("limit-above", (15700, 16000)),
                         ("limit-below", (15000, 16000))):
        made = m.scratch(".png")
        write_png(made, w, h, 4, 3, huge_rows(w, h), palette)
        need = w * h * 4
        side = "above" if need > 10 ** 9 else "below"
        m.add(made, f"{name}-{w}x{h}.png", "PNG", (w, h),
              f"{MARKS} on one colour; palette with 4 bits per pixel; decoded at 4 bytes per pixel "
              f"{need} bytes, {side} the limit of 1000000000 bytes")


FOLDER = [
    ("anim.gif", (200, 150), 2),
    ("bird.webp", (160, 120), 5),
    ("cat.bmp", (160, 120), 8),
    ("img1.png", (400, 300), 7),
    ("img2.png", (120, 90), 4),
    ("img10.png", (240, 180), 0),
    ("moon.jpg", (200, 150), 1),
    ("notes.txt", None, 9),
    ("sun.tif", (120, 90), 6),
    ("tree.avif", (200, 150), 3),
]


def set_folder_times() -> None:
    """Set the modification times in images/folder/: one day apart, in the order of the third field."""
    for name, _, day in FOLDER:
        stamp = FOLDER_TIME + day * 86400
        os.utime(OUT / "folder" / name, (stamp, stamp))


def natural_key(name: str) -> list[tuple[int, int, str]]:
    """Sort key that orders runs of digits by their value."""
    parts = []
    run_start = 0
    for index in range(1, len(name) + 1):
        if index == len(name) or name[index].isdigit() != name[run_start].isdigit():
            piece = name[run_start:index]
            parts.append((0, int(piece), "") if piece.isdigit() else (1, 0, piece))
            run_start = index
    return parts


def make_folder(m: Manifest) -> None:
    """Small pictures of mixed formats whose names, times, sizes and types give four different orders."""
    for index, (name, size, _) in enumerate(FOLDER):
        suffix = Path(name).suffix
        made = m.scratch(suffix)
        if size is None:
            made.write_text("These are notes, not a picture.\n", encoding="utf-8")
            m.add(made, f"folder/{name}", "none", (0, 0), "a text file: skipped when switching images", frames=0)
            continue
        w, h = size
        shown = f"{MARKS}; shows its file name {name}"
        hue = index / len(FOLDER)
        im = card(w, h, words=name, hue=hue)
        if suffix == ".gif":
            pair = [card(w, h, words=name, hue=hue + 0.08 * n) for n in range(4)]
            save_all(made, pair, duration=[200, 400, 200, 400], loop=0)
            m.add(made, f"folder/{name}", "GIF", size, f"{shown}; the background colour changes with each frame",
                  frames=4, delays=[200, 400, 200, 400])
            continue
        if suffix == ".avif":
            source = m.scratch(".png")
            im.save(source)
            avifenc(made, [source], ["-q", "70", "-y", "420"])
        elif suffix == ".jpg":
            im.save(made, quality=90)
        elif suffix == ".webp":
            im.save(made, quality=80)
        elif suffix == ".tif":
            im.save(made, compression="raw")
        else:
            im.save(made)
        formats = {".avif": "AVIF", ".jpg": "JPEG", ".webp": "WebP", ".tif": "TIFF", ".bmp": "BMP", ".png": "PNG"}
        m.add(made, f"folder/{name}", formats[suffix], size, shown)
    set_folder_times()
    rows = {Path(r.path).name: r for r in m.rows if r.path.startswith("folder/")}
    images = [name for name, size, _ in FOLDER if size is not None]
    days = {name: day for name, _, day in FOLDER}
    orders = {
        "Name (digits by value)": sorted(images, key=natural_key),
        "Name (character by character)": sorted(images),
        "Date Modified (oldest first)": sorted(images, key=lambda n: days[n]),
        "Size (smallest first)": sorted(images, key=lambda n: rows[n].bytes),
        "Type (by file extension, then by name with digits by value)":
            sorted(images, key=lambda n: (Path(n).suffix, natural_key(n))),
    }
    lines = ["sort\torder of the images in folder/ (notes.txt is skipped)"]
    lines += [f"{sort}\t{' '.join(order)}" for sort, order in orders.items()]
    (OUT / "folder-orders.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")


def make_other(m: Manifest) -> None:
    made = m.scratch(".xyz")
    made.write_text("This file is not an image.\n", encoding="utf-8")
    m.add(made, "not-an-image.xyz", "none", (0, 0),
          "a text file with an ending the viewer does not know: the file name and the reason", frames=0)
    made = m.scratch(".jpg")
    made.write_text("This file is a text file with the ending .jpg.\n", encoding="utf-8")
    m.add(made, "text-file.jpg", "none", (0, 0),
          "a text file with the ending .jpg: the file name and the reason", frames=0)


def generate() -> None:
    """Write all images and the manifest."""
    for tool in ("avifenc", "avifdec", "magick"):
        if shutil.which(tool) is None:
            raise SystemExit(f"{tool} is not installed")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        m = Manifest(Path(work))
        for make in (make_jpeg, make_png, make_gif, make_webp, make_bmp_tiff_ico, make_avif, make_avif_kinds,
                     make_other, make_folder, make_huge, make_photos):
            make(m)
            print(f"{make.__name__}: {len(m.rows)} files", flush=True)
        m.write()


CORNERS = (("top-left", RED), ("top-right", GREEN), ("bottom-left", BLUE), ("bottom-right", YELLOW))


def corner_points(w: int, h: int) -> list[tuple[int, int]]:
    """The centres of the four corner blocks of a shown picture."""
    b = block_size(w, h)
    return [(b // 2, b // 2), (w - 1 - b // 2, b // 2), (b // 2, h - 1 - b // 2), (w - 1 - b // 2, h - 1 - b // 2)]


def nearest_pure(colour: Iterable[float]) -> tuple[int, ...]:
    """The corner of the RGB cube a colour is nearest to."""
    return tuple(255 if c >= 128 else 0 for c in colour)


MAGICK_ORIENTATION = {"TopLeft": 1, "TopRight": 2, "BottomRight": 3, "BottomLeft": 4,
                      "LeftTop": 5, "RightTop": 6, "RightBottom": 7, "LeftBottom": 8}


@dataclasses.dataclass
class View:
    """What a second reader finds in a file."""

    sizes: list[tuple[int, int]]
    delays: list[int]
    orientation: int
    shown: tuple[int, int]
    colours: list[tuple[int, ...]]


def magick_view(path: Path, w: int, h: int) -> View:
    """Read a file with ImageMagick; the corner colours are those of the turned picture of `w` x `h`."""
    listing = run(["magick", "identify", "-quiet", "-format", "%w %h %T %[orientation]\n", str(path)])
    table = [line.split() for line in listing.splitlines() if line.strip()]
    sizes = [(int(t[0]), int(t[1])) for t in table]
    probes = " ".join(f"%[fx:p{{{x},{y}}}.r] %[fx:p{{{x},{y}}}.g] %[fx:p{{{x},{y}}}.b]" for x, y in corner_points(w, h))
    index = sizes.index((w, h)) if (w, h) in sizes else 0
    out = run(["magick", f"{path}[{index}]", "-auto-orient", "-format", f"%w %h {probes}\n", "info:"]).split()
    values = [float(v) * 255 for v in out[2:]]
    return View(sizes, [int(t[2]) * 10 for t in table], MAGICK_ORIENTATION.get(table[0][3], 1),
                (int(out[0]), int(out[1])), [nearest_pure(values[i:i + 3]) for i in range(0, 12, 3)])


def avif_view(path: Path, work: Path) -> View:
    """Read an AVIF file: frames, delays and irot/imir with Pillow, the Exif item with ImageMagick,
    the picture with avifdec.

    avifdec turns the picture by irot and imir, and Pillow reports them as the orientation. The
    manifest takes them first too, so the Exif item is not read here.
    """
    with Image.open(path) as im:
        sizes = [im.size] * getattr(im, "n_frames", 1)
        container = im.getexif().get(0x0112, 1)
        delays = []
        for index in range(len(sizes)):
            im.seek(index)
            im.load()
            delays.append(round(im.info.get("duration", 0)))
    orientation = container
    decoded = work / "decoded.png"
    run(["avifdec", "-j", "1", str(path), str(decoded)])
    with Image.open(decoded) as im:
        pixels = np.asarray(im.convert("RGB"))
    h, w = pixels.shape[:2]
    colours = [nearest_pure(pixels[y, x]) for x, y in corner_points(w, h)]
    return View(sizes, delays, orientation, (w, h), colours)


def huge_view(path: Path) -> View:
    """Read a picture that is too large for ImageMagick's pixel cache: the header with ImageMagick, the pixels with Pillow."""
    listing = run(["magick", "identify", "-ping", "-format", "%w %h\n", str(path)]).split()
    Image.MAX_IMAGE_PIXELS = None
    with Image.open(path) as im:
        im.load()
        palette = im.getpalette()
        colours = []
        for point in corner_points(*im.size):
            index = im.getpixel(point)
            colours.append(tuple(palette[3 * index:3 * index + 3]))
        return View([(int(listing[0]), int(listing[1]))], [0], 1, im.size, colours)


def check_row(row: Row, work: Path) -> list[str]:
    """Compare one manifest line with what a second reader finds; return the differences."""
    path = OUT / row.path
    problems = []
    if not path.is_file():
        return ["file is missing"]
    if path.stat().st_size != row.bytes:
        problems.append(f"size {path.stat().st_size} bytes, manifest {row.bytes}")
    if row.format == "none" or "cut-off" in row.path:
        return problems
    shown = (row.height, row.width) if row.orientation >= 5 else (row.width, row.height)
    if row.format == "AVIF":
        view = avif_view(path, work)
    elif row.width * row.height > 10 ** 8:
        view = huge_view(path)
    else:
        view = magick_view(path, *shown)
    if row.format == "ICO":
        if max(view.sizes) != (row.width, row.height):
            problems.append(f"largest size {max(view.sizes)}, manifest {row.width} x {row.height}")
    else:
        if len(view.sizes) != row.frames:
            problems.append(f"{len(view.sizes)} frames, manifest {row.frames}")
        if any(size != (row.width, row.height) for size in view.sizes):
            problems.append(f"stored size {view.sizes[0]}, manifest {row.width} x {row.height}")
    if view.orientation != row.orientation:
        problems.append(f"orientation {view.orientation}, manifest {row.orientation}")
    if view.shown != shown:
        problems.append(f"shown size {view.shown}, expected {shown}")
    if row.frames > 1 and ",".join(str(d) for d in view.delays) != row.delays_ms:
        problems.append(f"delays {view.delays}, manifest {row.delays_ms}")
    if "gray" not in row.shown.split(";")[0]:
        for (place, colour), found in zip(CORNERS, view.colours):
            if tuple(found) != colour:
                problems.append(f"{place} block is {found}, expected {colour}")
    return problems


# The images in this folder are written and listed by tests/save_images.py.
OTHER_GENERATOR = "save/"


def check() -> int:
    """Read every listed file with a second reader; return the number of files with differences."""
    rows = read_manifest()
    listed = {row.path for row in rows} | {"manifest.tsv", "folder-orders.tsv"}
    on_disk = {p.relative_to(OUT).as_posix() for p in OUT.rglob("*") if p.is_file()}
    on_disk = {path for path in on_disk if not path.startswith(OTHER_GENERATOR)}
    bad = 0
    for extra in sorted(on_disk - listed):
        print(f"{extra}: not in the manifest")
        bad += 1
    with tempfile.TemporaryDirectory() as work:
        for row in rows:
            problems = check_row(row, Path(work))
            if problems:
                bad += 1
                print(f"{row.path}: {'; '.join(problems)}")
    print(f"{len(rows)} files checked, {bad} with differences")
    return bad


def main() -> int:
    parser = argparse.ArgumentParser(description="Write the test images of pixelview.")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--check", action="store_true", help="read every listed file with a second reader")
    group.add_argument("--times", action="store_true", help="only set the modification times in images/folder/")
    args = parser.parse_args()
    if args.check:
        return 1 if check() else 0
    if args.times:
        set_folder_times()
        return 0
    generate()
    return 0


if __name__ == "__main__":
    sys.exit(main())
