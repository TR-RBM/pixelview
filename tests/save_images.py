"""Writes the test images for save into tests/images/save/.

Run from the project root: python3 tests/save_images.py
Needs Pillow, numpy and avifenc (libavif). The images are generated, none comes from a photo.
"""

import io
import struct
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageCms, PngImagePlugin

OUT = Path(__file__).parent / "images" / "save"
WIDTH, HEIGHT = 60, 44


def smooth(width=WIDTH, height=HEIGHT, alpha=False):
    """A picture without symmetry: every rotation and every flip gives other pixels."""
    y, x = np.mgrid[0:height, 0:width]
    red = x * 255 // (width - 1)
    green = y * 255 // (height - 1)
    blue = (x + 3 * y) * 255 // (width + 3 * height)
    planes = [red, green, blue]
    if alpha:
        planes.append(255 - x * y * 200 // ((width - 1) * (height - 1)))
    data = np.stack(planes, axis=-1).astype(np.uint8)
    data[2:8, 3:15] = 255 if not alpha else [255, 255, 255, 255]
    return Image.fromarray(data)


def flat(width=WIDTH, height=HEIGHT, alpha=False):
    """Few colours in blocks, for the formats with a palette."""
    y, x = np.mgrid[0:height, 0:width]
    red = (x // 6) * 25
    green = (y // 6) * 30
    blue = ((x // 6 + 2 * (y // 6)) % 5) * 60
    planes = [red, green, blue]
    if alpha:
        planes.append(np.where((x // 6 + y // 6) % 4 == 0, 0, 255))
    data = np.stack(planes, axis=-1).astype(np.uint8)
    return Image.fromarray(data)


def profile():
    """An sRGB profile with a fixed creation date, so that each run writes the same bytes."""
    data = bytearray(ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes())
    data[24:36] = struct.pack(">6H", 2026, 1, 1, 0, 0, 0)
    return bytes(data)


def exif(orientation=None):
    block = Image.Exif()
    block[271] = "pixelview test"
    block[272] = "generated"
    if orientation is not None:
        block[274] = orientation
    block.get_ifd(0x8769)[36867] = "2026:01:02 03:04:05"
    return block.tobytes()


XMP = b'<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></x:xmpmeta>'


def jpeg():
    picture = smooth()
    for quality in (30, 75, 95):
        picture.save(OUT / f"quality_{quality}.jpg", quality=quality)
    picture.save(OUT / "progressive_420.jpg", quality=85, progressive=True, subsampling="4:2:0")
    picture.convert("L").save(OUT / "gray.jpg", quality=90)
    picture.save(OUT / "dpi.jpg", quality=90, dpi=(300, 150))
    picture.convert("CMYK").save(OUT / "cmyk.jpg", quality=90)
    picture.save(
        OUT / "metadata.jpg", quality=90, exif=exif(6), icc_profile=profile(), xmp=XMP, comment=b"a comment", dpi=(300, 150)
    )


def webp():
    picture = smooth()
    picture.save(OUT / "lossy.webp", quality=80)
    smooth(alpha=True).save(OUT / "lossy_alpha.webp", quality=80)
    picture.save(OUT / "lossy_metadata.webp", quality=80, exif=exif(8), icc_profile=profile(), xmp=XMP)
    picture.save(OUT / "lossless.webp", lossless=True)
    smooth(alpha=True).save(OUT / "lossless_metadata.webp", lossless=True, exif=exif(3), icc_profile=profile(), xmp=XMP)
    for orientation in range(1, 9):
        picture.save(OUT / f"lossy_exif_{orientation}.webp", quality=80, exif=exif(orientation))
    frames = [smooth().rotate(angle) for angle in (0, 10, 20)]
    durations = [70, 120, 200]
    frames[0].save(OUT / "animated_lossy.webp", save_all=True, append_images=frames[1:], duration=durations, loop=0, quality=80)
    frames[0].save(
        OUT / "animated_lossless.webp", save_all=True, append_images=frames[1:], duration=durations, loop=0, lossless=True
    )


def png():
    smooth().save(OUT / "rgb8.png")
    smooth().save(OUT / "dpi.png", dpi=(300, 150))
    smooth(alpha=True).save(
        OUT / "metadata.png", exif=exif(5), icc_profile=profile(), dpi=(300, 150), pnginfo=text_chunks()
    )
    palette = flat(alpha=True).quantize(colors=64)
    palette.save(OUT / "palette.png")
    smooth(alpha=True).convert("LA").save(OUT / "gray_alpha.png")
    frames = [flat().rotate(angle) for angle in (0, 90)]
    frames[0].save(OUT / "animated.png", save_all=True, append_images=frames[1:], duration=100)
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    gray = (x * 1000 + y * 77).astype(np.uint16)
    Image.fromarray(gray).save(OUT / "gray16.png")


def text_chunks():
    info = PngImagePlugin.PngInfo()
    info.add_text("Title", "pixelview test")
    info.add_itxt("XML:com.adobe.xmp", XMP.decode())
    return info


def gif():
    frames = [flat()]
    for step in (1, 2, 3):
        frame = flat().copy()
        frame.paste((250, 10 * step, 10), (6 * step, 6, 6 * step + 12, 18))
        frames.append(frame)
    durations = [50, 100, 150, 200]
    frames[0].save(OUT / "animated.gif", save_all=True, append_images=frames[1:], duration=durations, loop=3, optimize=True)
    frames[0].save(OUT / "animated_once.gif", save_all=True, append_images=frames[1:], duration=durations)
    frames[0].save(OUT / "animated_endless.gif", save_all=True, append_images=frames[1:], duration=durations, loop=0)
    flat(alpha=True).save(OUT / "still_alpha.gif")
    # Each frame brings its own palette of 200 colours; the composed second frame holds more than 256.
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    index = (x + y * 7) % 200
    first = Image.frombytes("P", (WIDTH, HEIGHT), index.astype(np.uint8).tobytes())
    first.putpalette(sum(([value, 0, 255 - value] for value in range(200)), []))
    second = Image.frombytes("P", (WIDTH // 2, HEIGHT), index[:, : WIDTH // 2].astype(np.uint8).tobytes())
    second.putpalette(sum(([0, value, 100] for value in range(200)), []))
    canvas = Image.new("RGB", (WIDTH, HEIGHT))
    canvas.paste(first.convert("RGB"))
    half = canvas.copy()
    half.paste(second.convert("RGB"))
    assert len(half.getcolors(100000)) > 256
    (OUT / "many_colors.gif").write_bytes(many_colors_gif(first, second))


def many_colors_gif(first, second):
    """Two frames with a local palette each; the second covers the left half and keeps the rest of the first."""

    def encoded(frame):
        stream = io.BytesIO()
        frame.save(stream, format="GIF")
        data = stream.getvalue()
        table = 3 * 2 ** ((data[10] & 7) + 1)
        start = data.index(b"\x2c", 13 + table)
        return data[13 : 13 + table], data[start + 10 : -1], data[10] & 7

    out = bytearray(b"GIF89a" + struct.pack("<HHBBB", WIDTH, HEIGHT, 0x70, 0, 0))
    out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00"
    for frame, width in ((first, WIDTH), (second, WIDTH // 2)):
        table, body, bits = encoded(frame)
        out += b"\x21\xf9\x04" + struct.pack("<BHB", 0x04, 10, 0) + b"\x00"
        out += b"\x2c" + struct.pack("<HHHHB", 0, 0, width, HEIGHT, 0x80 | bits) + table + body
    out += b"\x3b"
    return bytes(out)


def tiff():
    picture = smooth()
    picture.save(
        OUT / "lzw_metadata.tif",
        compression="tiff_lzw",
        dpi=(300, 150),
        icc_profile=profile(),
        description="pixelview test",
        software="save_images.py",
    )
    smooth(alpha=True).save(OUT / "rgba.tif")
    picture.save(OUT / "pages.tif", save_all=True, append_images=[picture.rotate(180)])
    picture.convert("CMYK").save(OUT / "cmyk.tif")
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    gray = (x * 1000 + y * 77).astype(np.uint16)
    Image.fromarray(gray).save(OUT / "gray16.tif")
    Image.fromarray(gray.astype(">u2")).save(OUT / "gray16_big_endian.tif")
    exif_folders_tiff()
    rgb16 = np.stack([x * 1000, y * 1400, (x + y) * 600], axis=-1).astype("<u2")
    subprocess.run(
        ["magick", "-size", f"{WIDTH}x{HEIGHT}", "-depth", "16", "-endian", "LSB", "rgb:-", "-orient", "RightTop",
         str(OUT / "rgb16_orientation_6.tif")],
        input=rgb16.tobytes(), check=True, timeout=60,
    )  # fmt: skip


def exif_folders_tiff():
    """A big-endian TIFF written by hand: orientation 7, an EXIF folder that holds an interoperability folder, a GPS folder."""
    out = bytearray(b"MM\x00\x2a" + bytes(4))

    def put(blob):
        if len(out) % 2:
            out.append(0)
        out.extend(blob)
        return len(out) - len(blob)

    def folder(entries):
        body = struct.pack(">H", len(entries))
        for tag, kind, count, value in sorted(entries):
            body += struct.pack(">HHI", tag, kind, count) + value
        return put(body + bytes(4))

    def short(value):
        return struct.pack(">HH", value, 0)

    def long(value):
        return struct.pack(">I", value)

    pixels = np.asarray(smooth()).tobytes()
    strip = put(pixels)
    interoperability = folder([(1, 2, 4, b"R98\x00")])
    date = b"2026:01:02 03:04:05\x00"
    photo = folder([(36867, 2, len(date), long(put(date))), (40965, 4, 1, long(interoperability))])
    position = folder([(1, 2, 2, b"N\x00\x00\x00")])
    make = b"pixelview test\x00"
    first = folder([
        (256, 3, 1, short(WIDTH)),
        (257, 3, 1, short(HEIGHT)),
        (258, 3, 3, long(put(struct.pack(">3H", 8, 8, 8)))),
        (259, 3, 1, short(1)),
        (262, 3, 1, short(2)),
        (271, 2, len(make), long(put(make))),
        (273, 4, 1, long(strip)),
        (274, 3, 1, short(7)),
        (277, 3, 1, short(3)),
        (278, 3, 1, short(HEIGHT)),
        (279, 4, 1, long(len(pixels))),
        (282, 5, 1, long(put(struct.pack(">II", 300, 1)))),
        (283, 5, 1, long(put(struct.pack(">II", 150, 1)))),
        (296, 3, 1, short(2)),
        (34665, 4, 1, long(photo)),
        (34853, 4, 1, long(position)),
    ])  # fmt: skip
    out[4:8] = long(first)
    (OUT / "exif_folders.tif").write_bytes(out)


def bmp_ico():
    smooth().save(OUT / "rgb.bmp")
    flat().quantize(colors=16).save(OUT / "palette.bmp")
    icon = smooth(64, 64, alpha=True)
    icon.save(OUT / "bitmaps.ico", sizes=[(16, 16), (32, 32), (48, 48)], bitmap_format="bmp")
    icon.save(OUT / "pngs.ico", sizes=[(32, 32), (64, 64)])


def avif():
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        source = folder / "source.png"
        smooth().save(source)
        alpha = folder / "alpha.png"
        smooth(alpha=True).save(alpha)
        plain_exif = folder / "exif.bin"
        plain_exif.write_bytes(exif())

        def encode(name, *arguments):
            subprocess.run(["avifenc", "-s", "8", *map(str, arguments), str(OUT / name)], check=True, capture_output=True, timeout=120)

        encode("lossless.avif", "--lossless", source)
        encode("lossless_alpha.avif", "--lossless", alpha)
        encode("lossless_irot_imir.avif", "--lossless", "--irot", "1", "--imir", "0", source)
        for orientation in range(1, 9):
            oriented = folder / f"oriented{orientation}.jpg"
            smooth().save(oriented, quality=95, exif=exif(orientation), icc_profile=profile())
            encode(f"lossless_exif_{orientation}.avif", "--lossless", oriented)
        encode("lossless_exif_without_orientation.avif", "--lossless", "--exif", plain_exif, source)
        encode("lossy.avif", "-q", "70", source)
        encode("lossy_10_bit.avif", "-q", "70", "-d", "10", source)
        encode("lossy_p3.avif", "-q", "90", "--cicp", "12/13/6", source)
        encode("grid.avif", "--lossless", "--grid", "2x1", smooth_file(folder, 128, 64))
        frames = []
        for index, angle in enumerate((0, 90, 180)):
            frame = folder / f"frame{index}.png"
            smooth(64, 64).rotate(angle).save(frame)
            frames.append(frame)
        encode("animated.avif", "--lossless", "--fps", "10", *frames)
    smooth().save(OUT / "pillow_metadata.avif", quality=80, exif=exif(3), icc_profile=profile(), xmp=XMP)


def smooth_file(folder, width, height):
    path = folder / f"smooth_{width}x{height}.png"
    smooth(width, height).save(path)
    return path


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for build in (jpeg, webp, png, gif, tiff, bmp_ico, avif):
        build()
    for path in sorted(OUT.iterdir()):
        print(f"{path.stat().st_size:7d}  {path.name}")
