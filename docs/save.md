## refid: 82

```text
/// Holds the orientation the file asks for now.
```

## refid: 83

```text
/// Holds the orientation the view shows: `file_orient` followed by the rotations of the user.
```

## refid: 84

```text
/// 10 is the fastest speed of the encoder. 12 megapixels take 6.9 s on one core. Speed 4 takes 42 s
/// for a file 22 % smaller.
```

## refid: 85

```text
/// The image crate itself uses this quality for AVIF. The quality of the original is not read.
```

## refid: 86

```text
/// Applies the curve to the colour channels at the bit depth of the image. Alpha stays.
```

## refid: 87

```text
/// The image crate decodes one entry of an ICO file, so each entry is decoded as a file of its own.
```

## refid: 88

```text
/// Writes a temporary file in the folder of the original and renames it over the original. After
/// any error the original is still the whole old file.
```

## refid: 89

```text
// An error of the folder sync is dropped: the file is renamed also on a file system that
        // cannot sync a folder.
```

