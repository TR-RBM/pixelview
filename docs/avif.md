## refid: 14

```text
/// `irot` turns anti-clockwise by quarter turns, then `imir` exchanges top and bottom (0) or left
/// and right (1); MIAF (ISO/IEC 23000-22) sets this order.
```

## refid: 15

```text
/// `irot` and `imir` come first, as MIAF says and as libavif, Pillow and ImageMagick read a file:
/// avifenc turns the EXIF orientation of a JPEG into `irot` and `imir` and sets the tag to 1, so
/// a reader that took the tag first would show such a file unturned. The EXIF tag counts only in
/// a file that has neither `irot` nor `imir`.
```

## refid: 16

```text
/// One track of the image sequence: where its samples lie in the file and how large its pictures are.
```

## refid: 17

```text
/// Walks the chunks of a track (`stco`) with their sample counts (`stsc`) and sample sizes (`stsz`).
/// A sample holds at least one byte and shares none, so a track has at most `len` samples.
```

## refid: 18

```text
/// The delay of each frame in milliseconds from the sample durations (`stts` runs of count and
/// duration in units of `timescale` per second). Each frame starts at its exact time rounded to a
/// whole millisecond, so the rounding does not add up over the animation. A frame of an animation
/// lasts 1 ms or longer, because 0 stands for a still image.
```

## refid: 19

```text
/// Feeds one sample to the decoder and returns the picture it holds.
```

## refid: 20

```text
/// The AVIF lines of the manifest. The files under large/ are not in Git; they count when the
    /// generator has made them.
```

## refid: 21

```text
/// What the top-level boxes other than `mdat` take, with 8 bytes for the header of `mdat`.
```

## refid: 22

```text
/// The image crate reads the stored pixels and the rotation from mp4parse, independent of the box reader here.
```

## refid: 23

```text
/// Looks up the four corner blocks of the shown picture in the stored pixels the image crate decodes.
```

## refid: 24

```text
/// Offset of the width in the sample entry of the first track.
```

## refid: 25

```text
/// Frame durations in units of the timescale, and the timescale, as `avifdec --info` prints them.
```

## refid: 26

```text
/// Largest difference to the frames avifdec writes, in units of 1/257 of an 8-bit step.
```

## refid: 27

```text
/// avifdec writes 16-bit values here, computed in floating point with the same bilinear chroma
    /// filter. Our 8-bit value is the exact value rounded: at most 1/2 step = 128.5/257 away. Theirs
    /// is at most half a 16-bit step plus its float error (below half a 16-bit step) away. Both
    /// are whole numbers, so they differ by at most 129/257 of an 8-bit step.
```

