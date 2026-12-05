## refid: 108

```text
/// Holds table K.1 of ITU-T T.81 (luminance quantization). libjpeg and the image crate scale this table.
```

## refid: 109

```text
/// Returns the segments between SOI and the first scan, and the offset where they end.
```

## refid: 110

```text
/// Returns the lowest quality whose scaled standard table quantizes on average no coarser than the luminance table of
/// the file. For a file written by libjpeg or the image crate this is the quality it was written with.
```

## refid: 111

```text
/// Returns the encoded image with the metadata segments of the original in front of it. Two segments are left
/// out: the Adobe segment, because it names another colour transform, and the Multi-Picture Format block, because
/// its offsets point behind the old image.
```

