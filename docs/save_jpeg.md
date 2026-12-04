## refid: 122

```text
/// Table K.1 of ITU-T T.81 (luminance quantization), the base that libjpeg and the image crate scale.
```

## refid: 123

```text
/// The segments between SOI and the first scan, and the offset where they end.
```

## refid: 124

```text
/// The lowest quality whose scaled standard table quantizes on average no coarser than the luminance table of
/// the file. For a file written by libjpeg or the image crate this is the quality it was written with.
```

## refid: 125

```text
/// The encoded image with the metadata segments of the original in front of it. Left out: the Adobe segment
/// (it names another colour transform) and the Multi-Picture Format block (its offsets point behind the old image).
```

