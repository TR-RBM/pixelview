## refid: 26

```text
/// The window's pixels as 0x00RRGGBB, rows top to bottom.
```

## refid: 27

```text
/// Where the shown image lies in the window: `scale` window pixels per image pixel, top-left corner at (`x`, `y`).
```

## refid: 28

```text
/// Changes the scale and keeps the image point under (`anchor_x`, `anchor_y`) in place.
```

## refid: 29

```text
/// Window pixels whose centers lie on the image.
```

## refid: 30

```text
/// Blends `over` onto `under` by `coverage` (0 to 255) in linear light.
```

## refid: 31

```text
/// The tone curve of the adjustments, ready for both drawing paths.
```

## refid: 32

```text
/// Colour of the window where no image lies.
```

## refid: 33

```text
/// Below this much work per thread, starting the thread costs more than it saves.
```

## refid: 34

```text
/// Runs `job` on parts of `range` on several threads. `work` is the number of pixels to read or write.
```

## refid: 35

```text
/// Lets threads write to pixels of one buffer. Each caller writes its own set of pixels.
```

## refid: 36

```text
/// Draws the background and the image into `clip`.
```

## refid: 37

```text
/// Per window column and row of `area`: the range of shown image pixels it covers, as fractions.
```

## refid: 38

```text
/// Window pixel index for position `along` on the axis that follows stored x and `across` on the other.
```

## refid: 39

```text
/// One image pixel per window pixel, for a view at 100 % or enlarged.
```

## refid: 40

```text
/// A window pixel's share of stored pixels along one axis: whole pixels `first..=last`,
/// of which the first and the last count only in part.
```

## refid: 41

```text
/// The average of all image pixels under each window pixel, taken in linear light, for a reduced view.
```

