## refid: 103

```text
/// How the three planes relate to R, G and B (ITU-T H.273, MatrixCoefficients).
```

## refid: 104

```text
/// The planes hold G, B and R.
```

## refid: 105

```text
/// Luma weights of red and blue as `kr / den` and `kb / den`.
```

## refid: 106

```text
/// Weights of the two chroma values (blue-difference, red-difference) in R, G and B, each as
    /// numerator and denominator.
```

## refid: 107

```text
/// Bytes from one row to the next.
```

## refid: 108

```text
/// One decoded picture. Samples above 8 bits are 16-bit values in the byte order of the machine.
```

## refid: 109

```text
/// Fraction bits of the fixed-point weights.
```

## refid: 110

```text
/// Scale of the chroma values that go into the kernel: 9 + 3 + 3 + 1 of the bilinear filter.
```

## refid: 111

```text
/// Turns sample values into 8-bit R, G and B with integer arithmetic.
```

## refid: 112

```text
/// The 8-bit value of a luma, alpha or identity sample.
```

## refid: 113

```text
/// R, G and B for a luma sample and two chroma values scaled by CHROMA_SCALE.
```

## refid: 114

```text
/// The row beside `row` that the triangle filter mixes in for output line `line`.
```

## refid: 115

```text
/// Fills `out` with one row of a chroma plane at full width, scaled by CHROMA_SCALE.
///
/// Subsampled chroma is spread with the triangle filter for chroma centred between the luma
/// samples: weights 3/4 and 1/4 in each subsampled direction.
```

## refid: 116

```text
/// Converts the lines from `first` on into `rows`, which holds whole lines of the output.
```

## refid: 117

```text
/// Pixels one thread converts at least. Starting a thread took as long as converting about 2400
/// pixels where this was measured, so a band of this size spends about 1/7 of its time on the start.
```

## refid: 118

```text
/// Converts a picture to 8-bit RGB, or to RGBA with the luma plane of `alpha` as straight alpha.
```

## refid: 119

```text
/// 255 times the normalised value of one channel as an exact fraction, from the equations of
    /// ITU-T H.273 solved for R, G and B.
```

## refid: 120

```text
/// True if `got` is the clamped exact value rounded to an integer, give or take 2^-24. Each
    /// weight is off by at most 2^-41 and meets inputs of at most 4095 + 2 * 32768 < 2^17 in sum.
```

## refid: 121

```text
/// With the YCgCo matrix at full range, luma 128 and Co at its middle, G is the spread Cg
    /// value rounded to a whole number.
```

