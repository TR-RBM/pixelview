## refid: 92

```text
/// Holds colour primaries 2 and transfer characteristics 2 of a colr box. Both values mean unspecified.
```

## refid: 93

```text
/// Holds matrix coefficients 6 (BT.601) and the full range flag. The AVIF encoder of the image crate
/// stores pixels this way.
```

## refid: 94

```text
/// Says where the bytes of an item are. `offset` is absolute, because the base offset of the box is
/// added on reading. For an appended item `offset` counts from the start of the bytes that `write`
/// appends.
```

## refid: 95

```text
/// Returns the place of an item in the file, if it is one run of bytes there.
```

## refid: 96

```text
/// Returns the range of the TIFF block of the Exif item in the file.
```

## refid: 97

```text
/// Puts the bytes of a new or an existing item into a new mdat box at the end of the file. A new item is tied to
    /// the primary item as its description (cdsc).
```

## refid: 98

```text
/// Sets irot and imir of the primary item and, in an image sequence, of the colour track.
```

## refid: 99

```text
/// Writes iloc with absolute offsets. `moved` gives the new place of an offset of the original file.
```

## refid: 100

```text
/// Lists the parts of the original file that get another length, each with the number of bytes it grows by.
```

## refid: 101

```text
/// Rebuilds the box with the transforms in the first sample entry of the colour track. libavif
/// reads the transforms of an image sequence there and not from the meta box.
```

## refid: 102

```text
/// An image sequence addresses its samples by file offset (stco, co64). These offsets move with the data.
```

## refid: 103

```text
/// Sets the EXIF orientation tag and the transforms of the container (irot, imir) to the same
/// orientation. libavif and the readers built on it follow the transforms and ignore the tag.
```

## refid: 104

```text
/// Carries EXIF, XMP, the ICC profile and the colour description of the original over to the newly encoded file.
```

