## refid: 28

```text
/// Reads big-endian fields from a byte slice; a read past its end is the error DAMAGED.
```

## refid: 29

```text
/// The next box as its type and its body; None at the end of the slice.
```

## refid: 30

```text
/// The top-level boxes a reader of the header needs, without the media data.
```

## refid: 31

```text
/// The `ftyp` box with its header.
```

## refid: 32

```text
/// The body of the `meta` box.
```

## refid: 33

```text
/// The `moov` box with its header.
```

## refid: 34

```text
/// Walks the top-level boxes: reads `ftyp`, `meta` and `moov` and seeks over every other box.
```

## refid: 35

```text
/// Where the first extent of an item lies.
```

## refid: 36

```text
/// What the `meta` box says about the primary item.
```

## refid: 37

```text
/// `irot`: quarter turns anti-clockwise.
```

## refid: 38

```text
/// `imir`: 0 exchanges top and bottom, 1 exchanges left and right.
```

## refid: 39

```text
/// End of the last byte of the primary item in the file, if it lies in the file.
```

## refid: 40

```text
/// The ids of the items of type `Exif`.
```

## refid: 41

```text
/// The ids of the items that describe item `target` (reference type `cdsc`).
```

## refid: 42

```text
/// The indexes (from 1) into `ipco` of the properties of item `target`, in their order.
```

## refid: 43

```text
/// Sets the rotation and the mirror from the `irot` and `imir` boxes among `boxes`.
```

## refid: 44

```text
/// What the `moov` box says about the colour track of an image sequence.
```

## refid: 45

```text
/// The first AV1 picture track of the `moov` box, given with its header.
```

## refid: 46

```text
/// Reads `count` bytes at `offset` of an item's first extent; None if they lie outside of it.
```

## refid: 47

```text
/// The value of the orientation tag (1 to 8) in the first directory of an Exif item.
```

