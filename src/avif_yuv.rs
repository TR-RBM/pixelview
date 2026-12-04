pub const BAD_PLANES: &str = "Frame data is damaged";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    I400,
    I420,
    I422,
    I444,
}

/// How the three planes relate to R, G and B (ITU-T H.273, MatrixCoefficients).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Matrix {
    /// The planes hold G, B and R.
    Identity,
    YCgCo,
    /// Luma weights of red and blue as `kr / den` and `kb / den`.
    KrKb { kr: i64, kb: i64, den: i64 },
}

impl Matrix {
    pub const BT709: Matrix = Matrix::KrKb { kr: 2126, kb: 722, den: 10000 };
    pub const FCC: Matrix = Matrix::KrKb { kr: 30, kb: 11, den: 100 };
    pub const BT601: Matrix = Matrix::KrKb { kr: 299, kb: 114, den: 1000 };
    pub const SMPTE240: Matrix = Matrix::KrKb { kr: 212, kb: 87, den: 1000 };
    pub const BT2020: Matrix = Matrix::KrKb { kr: 2627, kb: 593, den: 10000 };

    /// Weights of the two chroma values (blue-difference, red-difference) in R, G and B, each as
    /// numerator and denominator.
    fn weights(self) -> [[(i128, i128); 2]; 3] {
        match self {
            Matrix::Identity => [[(0, 1); 2]; 3],
            Matrix::YCgCo => [[(-1, 1), (1, 1)], [(1, 1), (0, 1)], [(-1, 1), (-1, 1)]],
            Matrix::KrKb { kr, kb, den } => {
                let (kr, kb, den) = (i128::from(kr), i128::from(kb), i128::from(den));
                let kg = den - kr - kb;
                [
                    [(0, 1), (2 * (den - kr), den)],
                    [(-2 * kb * (den - kb), den * kg), (-2 * kr * (den - kr), den * kg)],
                    [(2 * (den - kb), den), (0, 1)],
                ]
            }
        }
    }
}

pub struct Plane<'a> {
    pub data: &'a [u8],
    /// Bytes from one row to the next.
    pub stride: usize,
}

/// One decoded picture. Samples above 8 bits are 16-bit values in the byte order of the machine.
pub struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    pub depth: u8,
    pub full_range: bool,
    pub layout: Layout,
    pub matrix: Matrix,
    pub planes: [Plane<'a>; 3],
}

/// Fraction bits of the fixed-point weights.
const SHIFT: u32 = 40;
/// Scale of the chroma values that go into the kernel: 9 + 3 + 3 + 1 of the bilinear filter.
const CHROMA_SCALE: i128 = 16;

fn round_div(numerator: i128, denominator: i128) -> i64 {
    (2 * numerator + denominator).div_euclid(2 * denominator) as i64
}

/// Turns sample values into 8-bit R, G and B with integer arithmetic.
#[derive(Clone, Copy, Debug)]
struct Kernel {
    luma_zero: i64,
    luma_weight: i64,
    chroma_zero: i64,
    weights: [[i64; 2]; 3],
}

impl Kernel {
    fn new(depth: u8, full_range: bool, matrix: Matrix) -> Kernel {
        let step = 1i128 << (depth - 8);
        let peak = (1i128 << depth) - 1;
        let (luma_zero, luma_range, chroma_range) =
            if full_range { (0, peak, peak) } else { (16 * step, 219 * step, 224 * step) };
        let one = 255i128 << SHIFT;
        let weights = matrix
            .weights()
            .map(|pair| pair.map(|(n, d)| round_div(one * n, d * chroma_range * CHROMA_SCALE)));
        Kernel {
            luma_zero: luma_zero as i64,
            luma_weight: round_div(one, luma_range),
            chroma_zero: ((1i128 << (depth - 1)) * CHROMA_SCALE) as i64,
            weights,
        }
    }

    fn finish(sum: i64) -> u8 {
        ((sum + (1 << (SHIFT - 1))) >> SHIFT).clamp(0, 255) as u8
    }

    /// The 8-bit value of a luma, alpha or identity sample.
    fn luma(&self, sample: i64) -> u8 {
        Kernel::finish(self.luma_weight * (sample - self.luma_zero))
    }

    /// R, G and B for a luma sample and two chroma values scaled by CHROMA_SCALE.
    fn rgb(&self, luma: i64, blue: i64, red: i64) -> [u8; 3] {
        let base = self.luma_weight * (luma - self.luma_zero);
        let (blue, red) = (blue - self.chroma_zero, red - self.chroma_zero);
        self.weights.map(|[by_blue, by_red]| Kernel::finish(base + by_blue * blue + by_red * red))
    }
}

fn load(plane: &Plane, row: usize, count: usize, wide: bool, out: &mut [i64]) -> Result<(), String> {
    let width = if wide { 2 } else { 1 };
    let start = row.checked_mul(plane.stride).ok_or(BAD_PLANES)?;
    let bytes = plane.data.get(start..).and_then(|rest| rest.get(..count * width)).ok_or(BAD_PLANES)?;
    if wide {
        for (value, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
            *value = i64::from(u16::from_ne_bytes([pair[0], pair[1]]));
        }
    } else {
        for (value, byte) in out.iter_mut().zip(bytes) {
            *value = i64::from(*byte);
        }
    }
    Ok(())
}

/// The row beside `row` that the triangle filter mixes in for output line `line`.
fn neighbour(line: usize, row: usize, rows: usize) -> usize {
    if line == 0 {
        row
    } else if line % 2 == 1 {
        (row + 1).min(rows - 1)
    } else {
        row - 1
    }
}

/// Fills `out` with one row of a chroma plane at full width, scaled by CHROMA_SCALE.
///
/// Subsampled chroma is spread with the triangle filter for chroma centred between the luma
/// samples: weights 3/4 and 1/4 in each subsampled direction.
fn chroma_row(
    picture: &Picture,
    plane: &Plane,
    line: usize,
    near: &mut [i64],
    far: &mut [i64],
    out: &mut [i64],
) -> Result<(), String> {
    let wide = picture.depth > 8;
    if picture.layout == Layout::I444 {
        load(plane, line, picture.width, wide, out)?;
        out.iter_mut().for_each(|value| *value *= 16);
        return Ok(());
    }
    let columns = picture.width.div_ceil(2);
    if picture.layout == Layout::I422 {
        load(plane, line, columns, wide, near)?;
        near.iter_mut().for_each(|value| *value *= 4);
    } else {
        let rows = picture.height.div_ceil(2);
        load(plane, line / 2, columns, wide, near)?;
        load(plane, neighbour(line, line / 2, rows), columns, wide, far)?;
        near.iter_mut().zip(far.iter()).for_each(|(value, other)| *value = 3 * *value + *other);
    }
    for (x, value) in out.iter_mut().enumerate() {
        *value = 3 * near[x / 2] + near[neighbour(x, x / 2, columns)];
    }
    Ok(())
}

fn check(picture: &Picture) -> Result<(), String> {
    if !matches!(picture.depth, 8 | 10 | 12) {
        return Err(format!("Bit depth is not supported ({})", picture.depth));
    }
    if picture.width == 0 || picture.height == 0 {
        return Err(BAD_PLANES.into());
    }
    Ok(())
}

/// Converts the lines from `first` on into `rows`, which holds whole lines of the output.
fn convert_rows(colour: &Picture, alpha: Option<&Picture>, first: usize, rows: &mut [u8]) -> Result<(), String> {
    let width = colour.width;
    let channels = if alpha.is_some() { 4 } else { 3 };
    let kernel = Kernel::new(colour.depth, colour.full_range, colour.matrix);
    let alpha_kernel = alpha.map(|alpha| Kernel::new(alpha.depth, alpha.full_range, Matrix::Identity));
    let wide = colour.depth > 8;
    let half = width.div_ceil(2);
    let mut luma = vec![0i64; width];
    let mut blue = vec![0i64; width];
    let mut red = vec![0i64; width];
    let (mut near, mut far) = (vec![0i64; half], vec![0i64; half]);

    for (line, row) in (first..).zip(rows.chunks_exact_mut(width * channels)) {
        load(&colour.planes[0], line, width, wide, &mut luma)?;
        let pixels = row.chunks_exact_mut(channels).zip(&luma);
        if colour.layout == Layout::I400 {
            for (pixel, luma) in pixels {
                pixel[..3].fill(kernel.luma(*luma));
            }
        } else if colour.matrix == Matrix::Identity {
            load(&colour.planes[1], line, width, wide, &mut blue)?;
            load(&colour.planes[2], line, width, wide, &mut red)?;
            for ((pixel, green), (blue, red)) in pixels.zip(blue.iter().zip(&red)) {
                pixel[..3].copy_from_slice(&[kernel.luma(*red), kernel.luma(*green), kernel.luma(*blue)]);
            }
        } else {
            chroma_row(colour, &colour.planes[1], line, &mut near, &mut far, &mut blue)?;
            chroma_row(colour, &colour.planes[2], line, &mut near, &mut far, &mut red)?;
            for ((pixel, luma), (blue, red)) in pixels.zip(blue.iter().zip(&red)) {
                pixel[..3].copy_from_slice(&kernel.rgb(*luma, *blue, *red));
            }
        }
        if let (Some(alpha), Some(alpha_kernel)) = (alpha, &alpha_kernel) {
            load(&alpha.planes[0], line, width, alpha.depth > 8, &mut luma)?;
            for (pixel, opacity) in row.chunks_exact_mut(channels).zip(&luma) {
                pixel[3] = alpha_kernel.luma(*opacity);
            }
        }
    }
    Ok(())
}

/// Pixels one thread converts at least. Starting a thread took as long as converting about 2400
/// pixels where this was measured, so a band of this size spends about 1/7 of its time on the start.
const BAND_PIXELS: usize = 1 << 14;

/// Converts a picture to 8-bit RGB, or to RGBA with the luma plane of `alpha` as straight alpha.
pub fn to_rgb(colour: &Picture, alpha: Option<&Picture>) -> Result<Vec<u8>, String> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    to_rgb_on(threads, colour, alpha)
}

fn to_rgb_on(threads: usize, colour: &Picture, alpha: Option<&Picture>) -> Result<Vec<u8>, String> {
    check(colour)?;
    if let Some(alpha) = alpha {
        check(alpha)?;
        if (alpha.width, alpha.height) != (colour.width, colour.height) {
            return Err("Alpha frames differ in number or size from the color frames".into());
        }
    }
    if colour.matrix == Matrix::Identity && !matches!(colour.layout, Layout::I444 | Layout::I400) {
        return Err("Matrix coefficients are not supported (identity with subsampled chroma)".into());
    }
    let (width, height) = (colour.width, colour.height);
    let channels = if alpha.is_some() { 4 } else { 3 };
    let pixels = width.checked_mul(height).ok_or(BAD_PLANES)?;
    let mut out = vec![0u8; pixels.checked_mul(channels).ok_or(BAD_PLANES)?];
    let bands = threads.min(pixels / BAND_PIXELS).max(1);
    let band_lines = height.div_ceil(bands);
    if band_lines == height {
        convert_rows(colour, alpha, 0, &mut out)?;
        return Ok(out);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = out
            .chunks_mut(band_lines * width * channels)
            .enumerate()
            .map(|(band, rows)| scope.spawn(move || convert_rows(colour, alpha, band * band_lines, rows)))
            .collect();
        workers.into_iter().try_for_each(|worker| worker.join().unwrap_or(Err(BAD_PLANES.into())))
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRICES: [Matrix; 6] =
        [Matrix::BT709, Matrix::FCC, Matrix::BT601, Matrix::SMPTE240, Matrix::BT2020, Matrix::YCgCo];

    /// 255 times the normalised value of one channel as an exact fraction, from the equations of
    /// ITU-T H.273 solved for R, G and B.
    fn exact(depth: u8, full_range: bool, matrix: Matrix, luma: i64, chroma: [i64; 2]) -> [(i128, i128); 3] {
        let step = 1i128 << (depth - 8);
        let peak = (1i128 << depth) - 1;
        let middle = 1i128 << (depth - 1);
        let (zero, luma_range, chroma_range) =
            if full_range { (0, peak, peak) } else { (16 * step, 219 * step, 224 * step) };
        let luma = (i128::from(luma) - zero, luma_range);
        let difference = chroma.map(|value| (i128::from(value) - middle * 16, chroma_range * 16));
        let (kr, kb, kg) = match matrix {
            Matrix::KrKb { kr, kb, den } => {
                ((i128::from(kr), i128::from(den)), (i128::from(kb), i128::from(den)), (i128::from(den - kr - kb), i128::from(den)))
            }
            _ => ((0, 1), (0, 1), (1, 1)),
        };
        fn gcd(a: i128, b: i128) -> i128 {
            if b == 0 { a.abs() } else { gcd(b, a % b) }
        }
        fn lowest(n: i128, d: i128) -> (i128, i128) {
            let common = gcd(n, d).max(1) * d.signum();
            (n / common, d / common)
        }
        let add = |a: (i128, i128), b: (i128, i128)| lowest(a.0 * b.1 + b.0 * a.1, a.1 * b.1);
        let mul = |a: (i128, i128), b: (i128, i128)| lowest(a.0 * b.0, a.1 * b.1);
        let (pb, pr) = (difference[0], difference[1]);
        let (red, green, blue) = if matrix == Matrix::YCgCo {
            let t = add(luma, mul((-1, 1), pb));
            (add(t, pr), add(luma, pb), add(t, mul((-1, 1), pr)))
        } else {
            let red = add(luma, mul(mul((2, 1), (kr.1 - kr.0, kr.1)), pr));
            let blue = add(luma, mul(mul((2, 1), (kb.1 - kb.0, kb.1)), pb));
            let rest = add(luma, add(mul((-kr.0, kr.1), red), mul((-kb.0, kb.1), blue)));
            (red, mul(rest, (kg.1, kg.0)), blue)
        };
        [red, green, blue].map(|value| mul((255, 1), value))
    }

    /// True if `got` is the clamped exact value rounded to an integer, give or take 2^-24. Each
    /// weight is off by at most 2^-41 and meets inputs of at most 4095 + 2 * 32768 < 2^17 in sum.
    fn is_rounded(got: u8, value: (i128, i128)) -> bool {
        let (n, d) = value;
        assert!(d > 0);
        let clamped = n.clamp(0, 255 * d);
        let distance = (i128::from(got) * d - clamped).abs();
        distance << 25 <= d * ((1 << 24) + 2)
    }

    fn samples(depth: u8, scale: i64, seed: &mut u64) -> Vec<i64> {
        let peak = ((1i64 << depth) - 1) * scale;
        let middle = (1i64 << (depth - 1)) * scale;
        let foot = (16i64 << (depth - 8)) * scale;
        let mut values = vec![0, 1, foot - 1, foot, foot + 1, middle - 1, middle, middle + 1, peak - foot, peak - 1, peak];
        for _ in 0..12 {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            values.push((*seed >> 33) as i64 % (peak + 1));
        }
        values
    }

    #[test]
    fn kernel_rounds_the_exact_value() {
        let mut seed = 1;
        let mut checked = 0;
        for depth in [8, 10, 12] {
            for full_range in [true, false] {
                for matrix in MATRICES {
                    let kernel = Kernel::new(depth, full_range, matrix);
                    let lumas = samples(depth, 1, &mut seed);
                    let blues = samples(depth, 16, &mut seed);
                    let reds = samples(depth, 16, &mut seed);
                    for &luma in &lumas {
                        for &blue in &blues {
                            for &red in &reds {
                                let got = kernel.rgb(luma, blue, red);
                                let want = exact(depth, full_range, matrix, luma, [blue, red]);
                                for channel in 0..3 {
                                    assert!(
                                        is_rounded(got[channel], want[channel]),
                                        "{depth} bit, full {full_range}, {matrix:?}, Y {luma}, Cb {blue}/16, Cr {red}/16, \
                                         channel {channel}: got {}, exact {}/{}",
                                        got[channel],
                                        want[channel].0,
                                        want[channel].1
                                    );
                                    checked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 1_000_000);
    }

    #[test]
    fn luma_rounds_the_exact_value() {
        for depth in [8u8, 10, 12] {
            for full_range in [true, false] {
                let kernel = Kernel::new(depth, full_range, Matrix::Identity);
                for sample in 0..1i64 << depth {
                    let want = exact(depth, full_range, Matrix::YCgCo, sample, [8 << depth, 8 << depth])[1];
                    assert!(is_rounded(kernel.luma(sample), want), "{depth} bit, full {full_range}, sample {sample}");
                }
            }
        }
    }

    #[test]
    fn is_rounded_rejects_the_next_integer() {
        assert!(is_rounded(3, (7, 2)));
        assert!(is_rounded(4, (7, 2)));
        assert!(!is_rounded(5, (7, 2)));
        assert!(!is_rounded(2, (7, 2)));
        assert!(is_rounded(255, (300, 1)));
        assert!(!is_rounded(254, (300, 1)));
        assert!(is_rounded(0, (-5, 1)));
    }

    #[test]
    fn known_colours() {
        let full = Kernel::new(8, true, Matrix::BT601);
        assert_eq!(full.rgb(255, 128 * 16, 128 * 16), [255, 255, 255]);
        assert_eq!(full.rgb(0, 128 * 16, 128 * 16), [0, 0, 0]);
        assert_eq!(full.rgb(76, 85 * 16, 255 * 16), [254, 0, 0]);
        let limited = Kernel::new(8, false, Matrix::BT709);
        assert_eq!(limited.rgb(16, 128 * 16, 128 * 16), [0, 0, 0]);
        assert_eq!(limited.rgb(235, 128 * 16, 128 * 16), [255, 255, 255]);
        assert_eq!(limited.rgb(63, 102 * 16, 240 * 16), [255, 1, 0]);
        let deep = Kernel::new(10, false, Matrix::BT2020);
        assert_eq!(deep.rgb(64, 512 * 16, 512 * 16), [0, 0, 0]);
        assert_eq!(deep.rgb(940, 512 * 16, 512 * 16), [255, 255, 255]);
        let ycgco = Kernel::new(8, true, Matrix::YCgCo);
        assert_eq!(ycgco.rgb(100, (128 + 20) * 16, (128 - 30) * 16), [50, 120, 110]);
    }

    fn picture<'a>(width: usize, height: usize, layout: Layout, planes: [&'a [u8]; 3], strides: [usize; 3]) -> Picture<'a> {
        Picture {
            width,
            height,
            depth: 8,
            full_range: true,
            layout,
            matrix: Matrix::YCgCo,
            planes: [0, 1, 2].map(|index| Plane { data: planes[index], stride: strides[index] }),
        }
    }

    /// With the YCgCo matrix at full range, luma 128 and Co at its middle, G is the spread Cg
    /// value rounded to a whole number.
    fn spread(width: usize, height: usize, layout: Layout, chroma: &[u8]) -> Vec<i64> {
        let columns = if layout == Layout::I444 { width } else { width.div_ceil(2) };
        let rows = if layout == Layout::I420 { height.div_ceil(2) } else { height };
        assert_eq!(chroma.len(), columns * rows);
        let luma = vec![128u8; width * height];
        let flat = vec![128u8; chroma.len()];
        let source = picture(width, height, layout, [&luma, chroma, &flat], [width, columns, columns]);
        let rgb = to_rgb(&source, None).unwrap();
        rgb.chunks_exact(3).map(|pixel| i64::from(pixel[1])).collect()
    }

    fn triangle(width: usize, height: usize, layout: Layout, chroma: &[u8]) -> Vec<i64> {
        let columns = width.div_ceil(2);
        let at = |row: usize, column: usize| i64::from(chroma[row * columns + column]);
        let mut out = Vec::new();
        for y in 0..height {
            let (row, other_row) = if layout == Layout::I420 {
                let row = y / 2;
                let other = if y == 0 || (y == height - 1 && y % 2 == 1) { row } else if y % 2 == 1 { row + 1 } else { row - 1 };
                (row, other)
            } else {
                (y, y)
            };
            for x in 0..width {
                let column = x / 2;
                let other = if x == 0 || (x == width - 1 && x % 2 == 1) { column } else if x % 2 == 1 { column + 1 } else { column - 1 };
                let sum = 9 * at(row, column) + 3 * at(row, other) + 3 * at(other_row, column) + at(other_row, other);
                out.push((sum + 8).div_euclid(16));
            }
        }
        out
    }

    #[test]
    fn subsampled_chroma_is_spread_with_the_triangle_filter() {
        let mut seed = 7u64;
        for (width, height) in [(1usize, 1usize), (2, 2), (3, 3), (4, 4), (5, 2), (6, 5), (7, 7), (8, 3)] {
            for layout in [Layout::I420, Layout::I422] {
                let columns = width.div_ceil(2);
                let rows = if layout == Layout::I420 { height.div_ceil(2) } else { height };
                let chroma: Vec<u8> = (0..columns * rows)
                    .map(|_| {
                        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                        100 + (seed >> 58) as u8
                    })
                    .collect();
                assert_eq!(
                    spread(width, height, layout, &chroma),
                    triangle(width, height, layout, &chroma),
                    "{width} x {height} {layout:?}"
                );
            }
        }
    }

    #[test]
    fn bands_on_several_threads_give_the_same_pixels() {
        let (width, height) = (301usize, 233usize);
        let mut seed = 3u64;
        let mut noise = |count: usize| -> Vec<u8> {
            (0..count)
                .map(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (seed >> 56) as u8
                })
                .collect()
        };
        let (luma, opacity) = (noise(width * height), noise(width * height));
        let alpha = picture(width, height, Layout::I400, [&opacity, &[], &[]], [width, 0, 0]);
        for layout in [Layout::I420, Layout::I422, Layout::I444] {
            let columns = if layout == Layout::I444 { width } else { width.div_ceil(2) };
            let rows = if layout == Layout::I420 { height.div_ceil(2) } else { height };
            let (blue, red) = (noise(columns * rows), noise(columns * rows));
            let source = Picture {
                matrix: Matrix::BT601,
                ..picture(width, height, layout, [&luma, &blue, &red], [width, columns, columns])
            };
            let single = to_rgb_on(1, &source, Some(&alpha)).unwrap();
            assert_eq!(single.len(), width * height * 4);
            for threads in [2, 3, 4, 64] {
                assert!(to_rgb_on(threads, &source, Some(&alpha)).unwrap() == single, "{layout:?} on {threads} threads");
            }
        }
        assert!(width * height / BAND_PIXELS >= 4);
    }

    #[test]
    fn full_chroma_is_taken_as_it_is() {
        let chroma = [100, 110, 120, 130, 140, 150];
        assert_eq!(spread(3, 2, Layout::I444, &chroma), chroma.map(i64::from).to_vec());
    }

    #[test]
    fn gray_identity_and_alpha() {
        let luma = [0u8, 255, 16, 235];
        let gray = Picture { layout: Layout::I400, ..picture(2, 2, Layout::I400, [&luma, &[], &[]], [2, 0, 0]) };
        assert_eq!(to_rgb(&gray, None).unwrap(), [0, 0, 0, 255, 255, 255, 16, 16, 16, 235, 235, 235]);
        let (green, blue, red) = ([10u8, 20], [30u8, 40], [50u8, 60]);
        let planes = Picture { matrix: Matrix::Identity, ..picture(2, 1, Layout::I444, [&green, &blue, &red], [2, 2, 2]) };
        let wide_alpha: Vec<u8> = [0u16, 1023].iter().flat_map(|value| value.to_ne_bytes()).collect();
        let alpha = Picture { depth: 10, ..picture(2, 1, Layout::I400, [&wide_alpha, &[], &[]], [4, 0, 0]) };
        assert_eq!(to_rgb(&planes, Some(&alpha)).unwrap(), [50, 10, 30, 0, 60, 20, 40, 255]);
    }

    #[test]
    fn short_planes_are_an_error() {
        let luma = [0u8; 3];
        let gray = picture(2, 2, Layout::I400, [&luma, &[], &[]], [2, 0, 0]);
        assert_eq!(to_rgb(&gray, None), Err(BAD_PLANES.to_string()));
        let subsampled = Picture { matrix: Matrix::Identity, ..picture(2, 2, Layout::I420, [&[0; 4], &[0], &[0]], [2, 1, 1]) };
        assert!(to_rgb(&subsampled, None).is_err());
    }
}
