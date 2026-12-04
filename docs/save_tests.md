## refid: 127

```text
/// What the image crate reads: the stored pixels and the orientation of the file.
```

## refid: 128

```text
/// The picture the viewer shows after the turn, built with the operations of the image crate alone.
```

## refid: 129

```text
/// The EXIF value of `start` followed by the turn, found by trying the eight orientations of the image crate.
```

## refid: 130

```text
/// The adjustments applied to the colour channels and not to alpha: through the table at 8 bits, with the curve
/// itself at 16 bits.
```

## refid: 131

```text
/// Compares two pictures without printing their pixels on failure.
```

## refid: 132

```text
/// Reads the files with Pillow. None if python3 or Pillow is not installed.
```

## refid: 133

```text
/// Reads an AVIF file with avifdec of libavif, which applies irot and imir. None if avifdec is not installed.
```

## refid: 134

```text
/// Reads one EXIF tag with exiv2, for example Exif.Image.Orientation. The outer None: exiv2 is not installed.
```

## refid: 135

```text
/// Reads 16-bit samples with ImageMagick. None if magick is not installed.
```

## refid: 136

```text
/// An EXIF block in the given byte order with a maker name, an Exif sub-IFD and a thumbnail IFD.
```

## refid: 137

```text
/// The JPEG file with the EXIF block behind its JFIF segment.
```

## refid: 138

```text
/// The header segments of a JPEG file as (marker, payload), and the bytes from the first scan to the end.
```

## refid: 139

```text
/// Pillow decodes the original and the saved file; the saved one, oriented by its tag, must show the turned original.
```

## refid: 140

```text
/// An AVIF file as the image crate writes it (ravif), whose layout differs from the one of libavif.
```

## refid: 141

```text
/// Saves every lossless file with a turn in both directions, with or without the adjustments, and compares the
/// written file with the turned and adjusted original: read by the image crate, by Pillow and by ImageMagick.
```

## refid: 142

```text
// Pillow reduces 16-bit samples to 8 bits; ImageMagick has compared these files above.
```

## refid: 143

```text
// Pillow turns the pixels of a TIFF file by its orientation tag when it loads them.
```

## refid: 144

```text
/// The quantization tables of a JPEG file by their number.
```

## refid: 145

```text
/// Largest mean difference per sample, of 255, between a picture and its lossy copy.
```

## refid: 146

```text
/// The description avifdec prints of an AVIF file. None if avifdec is not installed.
```

## refid: 147

```text
/// A picture like a photo: soft shapes, fine texture and sensor noise.
```

## refid: 148

```text
/// Prints time, file size and PSNR of the AVIF encoder for a 12 megapixel picture; run with --ignored --nocapture.
```

