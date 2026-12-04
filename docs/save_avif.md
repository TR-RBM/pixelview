## refid: 106

```text
/// Colour primaries 2 and transfer characteristics 2 of a colr box: both unspecified.
```

## refid: 107

```text
/// Matrix coefficients 6 (BT.601) and the full range flag: how the AVIF encoder of the image crate stores pixels.
```

## refid: 108

```text
/// Where the bytes of an item are. `offset` is absolute (the base offset of the box is added on reading); for an
/// appended item it counts from the start of the bytes that `write` appends.
```

## refid: 109

```text
/// The place of an item in the file, if it is one run of bytes there.
```

## refid: 110

```text
/// The range of the TIFF block of the Exif item in the file.
```

## refid: 111

```text
/// Puts the bytes of a new or an existing item into a new mdat box at the end of the file. A new item is tied to
    /// the primary item as its description (cdsc).
```

## refid: 112

```text
/// Sets irot and imir of the primary item and, in an image sequence, of the colour track.
```

## refid: 113

```text
/// Writes iloc with absolute offsets; `moved` gives the new place of an offset of the original file.
```

## refid: 114

```text
/// The parts of the original file that get another length, each with the number of bytes it grows by.
```

## refid: 115

```text
/// Rebuilds the box with the transforms in the first sample entry of the colour track: libavif reads the transforms of
/// an image sequence there and not from the meta box.
```

## refid: 116

```text
/// An image sequence addresses its samples by file offset (stco, co64); these move with the data.
```

## refid: 117

```text
/// Sets the EXIF orientation tag and the transforms of the container (irot, imir) to the same orientation: libavif
/// and the readers built on it follow the transforms and ignore the tag.
```

## refid: 118

```text
/// Carries EXIF, XMP, the ICC profile and the colour description of the original over to the newly encoded file.
```

