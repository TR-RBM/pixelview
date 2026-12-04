## refid: 83

```text
/// Reads big-endian fields from a byte slice; a read past its end is the error DAMAGED.
```

## refid: 84

```text
/// The next box as its type and its body; None at the end of the slice.
```

## refid: 85

```text
/// The top-level boxes a reader of the header needs, without the media data.
```

## refid: 86

```text
/// The `ftyp` box with its header.
```

## refid: 87

```text
/// The body of the `meta` box.
```

## refid: 88

```text
/// The `moov` box with its header.
```

## refid: 89

```text
/// Walks the top-level boxes: reads `ftyp`, `meta` and `moov` and seeks over every other box.
```

## refid: 90

```text
/// Where the first extent of an item lies.
```

## refid: 91

```text
/// What the `meta` box says about the primary item.
```

## refid: 92

```text
/// `irot`: quarter turns anti-clockwise.
```

## refid: 93

```text
/// `imir`: 0 exchanges top and bottom, 1 exchanges left and right.
```

## refid: 94

```text
/// End of the last byte of the primary item in the file, if it lies in the file.
```

## refid: 95

```text
/// The ids of the items of type `Exif`.
```

## refid: 96

```text
/// The ids of the items that describe item `target` (reference type `cdsc`).
```

## refid: 97

```text
/// The indexes (from 1) into `ipco` of the properties of item `target`, in their order.
```

## refid: 98

```text
/// Sets the rotation and the mirror from the `irot` and `imir` boxes among `boxes`.
```

## refid: 99

```text
/// What the `moov` box says about the colour track of an image sequence.
```

## refid: 100

```text
/// The first AV1 picture track of the `moov` box, given with its header.
```

## refid: 101

```text
/// Reads `count` bytes at `offset` of an item's first extent; None if they lie outside of it.
```

## refid: 102

```text
/// The value of the orientation tag (1 to 8) in the first directory of an Exif item.
```

