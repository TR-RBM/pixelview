## refid: 38

```text
/// Says how the three planes relate to R, G and B (ITU-T H.273, MatrixCoefficients).
```

## refid: 39

```text
/// The planes hold G, B and R.
```

## refid: 40

```text
/// Holds the luma weights of red and blue as `kr / den` and `kb / den`.
```

## refid: 41

```text
/// Returns the weights of the two chroma values (blue-difference, red-difference) in R, G and
    /// B, each as numerator and denominator.
```

## refid: 42

```text
/// Samples above 8 bits are 16-bit values in the byte order of the machine.
```

## refid: 43

```text
/// The fixed-point weights have this many fraction bits.
```

## refid: 44

```text
/// The chroma values that go into the kernel are scaled by the sum of the weights 9 + 3 + 3 + 1 of
/// the bilinear filter.
```

## refid: 45

```text
/// Returns the 8-bit value of a luma, alpha or identity sample.
```

## refid: 46

```text
/// `blue` and `red` are chroma values scaled by CHROMA_SCALE.
```

## refid: 47

```text
/// Returns the row beside `row` that the triangle filter mixes in for output line `line`.
```

## refid: 48

```text
/// Fills `out` with one row of a chroma plane at full width, scaled by CHROMA_SCALE.
///
/// The triangle filter for chroma centred between the luma samples spreads subsampled chroma. Its
/// weights are 3/4 and 1/4 in each subsampled direction.
```

## refid: 49

```text
/// Converts the lines from `first` on into `rows`, which holds whole lines of the output.
```

## refid: 50

```text
/// One thread converts at least this many pixels. Starting a thread took as long as converting
/// about 2400 pixels where this was measured, so a band of this size spends about 1/7 of its time
/// on the start.
```

## refid: 51

```text
/// Converts a picture to 8-bit RGB, or to RGBA with the luma plane of `alpha` as straight alpha.
```

## refid: 52

```text
/// Returns 255 times the normalised value of each channel as an exact fraction, from the
    /// equations of ITU-T H.273 solved for R, G and B.
```

## refid: 53

```text
/// Returns true if `got` is the clamped exact value rounded to an integer, give or take 2^-24.
    /// Each weight is off by at most 2^-41 and meets inputs of at most 4095 + 2 * 32768 < 2^17 in sum.
```

## refid: 54

```text
/// With the YCgCo matrix at full range, luma 128 and Co at its middle, G is the spread Cg
    /// value rounded to a whole number.
```

