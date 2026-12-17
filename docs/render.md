## refid: 69

```text
/// Holds the pixels of the window as 0x00RRGGBB. The rows run from top to bottom.
```

## refid: 70

```text
/// Says where the shown image lies in the window: `scale` window pixels per image pixel, with the
/// top-left corner at (`x`, `y`).
```

## refid: 71

```text
/// Changes the scale and keeps the image point under (`anchor_x`, `anchor_y`) in place.
```

## refid: 72

```text
/// Returns the window pixels whose centres lie on the image.
```

## refid: 73

```text
/// Blends `over` onto `under` by `coverage` (0 to 255) in linear light.
```

## refid: 74

```text
/// Holds the tone curve of the adjustments for both drawing paths: `direct` takes an sRGB value,
/// `from_linear` takes a value in linear light.
```

## refid: 75

```text
/// Returns the colour of the window where no image lies.
```

## refid: 76

```text
/// Below this much work per thread, starting the thread costs more than it saves.
```

## refid: 77

```text
/// Runs `job` on parts of `range` on several threads. `work` is the number of pixels to read or write.
```

## refid: 78

```text
/// Lets threads write to pixels of one buffer. Each caller writes its own set of pixels.
```

## refid: 79

```text
/// Returns for each window column and each window row of `area` the range of shown image pixels
/// it covers, as fractions.
```

## refid: 80

```text
/// Returns the window pixel index for position `along` on the axis that follows stored x and
/// `across` on the other axis.
```

## refid: 81

```text
/// Takes one image pixel per window pixel. This path draws a view at 100 % or enlarged.
```

## refid: 82

```text
/// Holds the share of stored pixels of a window pixel along one axis: the whole pixels
/// `first..=last`, of which the first and the last count only in part.
```

## refid: 83

```text
/// Takes the average of all image pixels under each window pixel in linear light. This path draws
/// a reduced view.
```

## refid: 317

```text
/// How many times cheaper a pixel is to copy than to sample; a copy of a 1080p frame then runs on
/// 4 threads instead of 31, which the memory bandwidth limits anyway.
```

## refid: 318

```text
/// The `length` pixels from `index` on, for one thread; the threads of a draw take distinct rows.
```

## refid: 319

```text
/// How a picture stores its pixels: an image frame as bytes with 3 or 4 channels, a video frame as
/// words 0x00RRGGBB with rows of `stride` words, which are always opaque.
```

## refid: 320

```text
// A frame shown at its own size, not turned, is copied row by row; the top byte of
            // mpv's bgr0 is padding and is cleared, as the window buffer wants it zero.
```

