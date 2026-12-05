## refid: 13

```text
/// `irot` turns anti-clockwise by quarter turns. Then `imir` exchanges top and bottom (0) or left
/// and right (1). MIAF (ISO/IEC 23000-22) sets this order.
```

## refid: 14

```text
/// `irot` and `imir` come before the EXIF tag. MIAF says so, and libavif, Pillow and ImageMagick
/// read a file that way. avifenc turns the EXIF orientation of a JPEG into `irot` and `imir` and
/// sets the tag to 1. A reader that took the tag first would show such a file unturned. The EXIF
/// tag counts only in a file that has neither `irot` nor `imir`.
```

## refid: 15

```text
/// Holds the offset in the file and the size of each sample.
```

## refid: 16

```text
/// A sample holds at least one byte and shares none, so a track has at most `len` samples.
```

## refid: 17

```text
/// Returns the delay of each frame in milliseconds. `runs` holds the `stts` entries: a count of
/// samples and their duration in units of 1/`timescale` second. Each frame starts at its exact
/// time rounded to a whole millisecond, so that the rounding does not add up over the animation.
/// A frame of an animation lasts 1 ms or longer, because 0 stands for a still image.
```

## refid: 18

```text
/// The files under large/ are not in Git. They count when tests/make_images.py has made them.
```

## refid: 19

```text
/// Returns the bytes of the top-level boxes other than `mdat`, plus 8 bytes for the header of `mdat`.
```

## refid: 20

```text
/// The image crate reads the stored size and the rotation with mp4parse, so it does not depend
    /// on the box reader in avif_boxes.rs.
```

## refid: 21

```text
/// Looks up the four corner blocks of the shown picture in the stored pixels that the image
    /// crate decodes.
```

## refid: 22

```text
/// Returns the offset of the width in the sample entry of the first track. The width lies
    /// 24 bytes after the type `av01`.
```

## refid: 23

```text
/// Returns the frame durations in units of the timescale, and the timescale, as
    /// `avifdec --info` prints them.
```

## refid: 24

```text
/// Returns the largest difference to the frames avifdec writes, in units of 1/257 of an 8-bit step.
```

## refid: 25

```text
/// avifdec writes 16-bit values, computed in floating point with the same bilinear chroma
    /// filter. The 8-bit value of pixelview is the exact value rounded, so it is at most half a step
    /// (128.5/257) away. The value of avifdec is at most half a 16-bit step plus its float error
    /// (below half a 16-bit step) away. Both values are whole numbers, so they differ by at most
    /// 129/257 of an 8-bit step.
```

