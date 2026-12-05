## refid: 113

```text
/// Returns what the image crate reads: the stored pixels and the orientation of the file.
```

## refid: 114

```text
/// Returns the picture the viewer shows after the turn, built with the operations of the image crate alone.
```

## refid: 115

```text
/// Returns the EXIF value of `start` followed by the turn, found by trying the eight orientations of the image crate.
```

## refid: 116

```text
/// Applies the adjustments to the colour channels and not to alpha: through the table at 8 bits, with the curve
/// itself at 16 bits.
```

## refid: 117

```text
/// Compares two pictures without printing their pixels on failure.
```

## refid: 118

```text
/// Reads the files with Pillow. Returns None if python3 or Pillow is not installed.
```

## refid: 119

```text
/// Reads an AVIF file with avifdec of libavif, which applies irot and imir. Returns None if avifdec is not installed.
```

## refid: 120

```text
/// Reads one EXIF tag with exiv2, for example Exif.Image.Orientation. The outer None means that exiv2 is not installed.
```

## refid: 121

```text
/// Reads 16-bit samples with ImageMagick. Returns None if magick is not installed.
```

## refid: 122

```text
/// Returns an EXIF block in the given byte order with a maker name, an Exif sub-IFD and a thumbnail IFD.
```

## refid: 123

```text
/// Returns the JPEG file with the EXIF block behind its JFIF segment.
```

## refid: 124

```text
/// Returns the header segments of a JPEG file as (marker, payload), and the bytes from the first scan to the end.
```

## refid: 125

```text
/// Pillow decodes the original and the saved file. The saved file, oriented by its tag, must show the turned original.
```

## refid: 126

```text
/// Returns an AVIF file as the image crate writes it (ravif). Its layout differs from the one of libavif.
```

## refid: 127

```text
/// Saves every lossless file with a turn in both directions, with or without the adjustments, and compares the
/// written file with the turned and adjusted original: read by the image crate, by Pillow and by ImageMagick.
```

## refid: 128

```text
// Pillow reduces 16-bit samples to 8 bits. ImageMagick has compared these files above.
```

## refid: 129

```text
// Pillow turns the pixels of a TIFF file by its orientation tag when it loads them.
```

## refid: 130

```text
/// Returns the quantization tables of a JPEG file by their number.
```

## refid: 131

```text
/// A picture and its lossy copy may differ by this mean difference per sample, on the scale 0 to 255.
```

## refid: 132

```text
/// Returns the description avifdec prints of an AVIF file, or None if avifdec is not installed.
```

## refid: 133

```text
/// Returns a picture like a photo: soft shapes, fine texture and sensor noise.
```

## refid: 134

```text
/// Prints time, file size and PSNR of the AVIF encoder for a 12 megapixel picture. Run it with --ignored --nocapture.
```

