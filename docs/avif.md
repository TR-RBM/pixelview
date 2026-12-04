## refid: 70

```text
/// `irot` turns anti-clockwise by quarter turns, then `imir` exchanges top and bottom (0) or left
/// and right (1); MIAF (ISO/IEC 23000-22) sets this order.
```

## refid: 71

```text
/// One track of the image sequence: where its samples lie in the file and how large its pictures are.
```

## refid: 72

```text
/// Walks the chunks of a track (`stco`) with their sample counts (`stsc`) and sample sizes (`stsz`).
/// A sample holds at least one byte and shares none, so a track has at most `len` samples.
```

## refid: 73

```text
/// The delay of each frame in milliseconds from the sample durations (`stts` runs of count and
/// duration in units of `timescale` per second). Each frame starts at its exact time rounded to a
/// whole millisecond, so the rounding does not add up over the animation. A frame of an animation
/// lasts 1 ms or longer, because 0 stands for a still image.
```

## refid: 74

```text
/// Feeds one sample to the decoder and returns the picture it holds.
```

## refid: 75

```text
/// The AVIF lines of the manifest. The files under large/ are not in Git; they count when the
    /// generator has made them.
```

## refid: 76

```text
/// What the top-level boxes other than `mdat` take, with 8 bytes for the header of `mdat`.
```

## refid: 77

```text
/// The image crate reads the stored pixels and the rotation from mp4parse, independent of the box reader here.
```

## refid: 78

```text
/// Looks up the four corner blocks of the shown picture in the stored pixels the image crate decodes.
```

## refid: 79

```text
/// Offset of the width in the sample entry of the first track.
```

## refid: 80

```text
/// Frame durations in units of the timescale, and the timescale, as `avifdec --info` prints them.
```

## refid: 81

```text
/// Largest difference to the frames avifdec writes, in units of 1/257 of an 8-bit step.
```

## refid: 82

```text
/// avifdec writes 16-bit values here, computed in floating point with the same bilinear chroma
    /// filter. Our 8-bit value is the exact value rounded: at most 1/2 step = 128.5/257 away. Theirs
    /// is at most half a 16-bit step plus its float error (below half a 16-bit step) away. Both
    /// are whole numbers, so they differ by at most 129/257 of an 8-bit step.
```

