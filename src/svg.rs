//! SVG and SVGZ files, drawn with resvg into an RGBA frame.

use std::path::Path;
use std::sync::LazyLock;

use resvg::tiny_skia::{PixmapMut, Transform};
use resvg::usvg::{self, FontdbResolver, Options, Resolvers, Tree};

use crate::avif_boxes::DAMAGED;
use crate::frame::Frame;
use crate::loader::TOO_LARGE;

/// The longer side a drawing gets at least, in pixels: the width of a 4K screen, so that fitting
/// a small drawing into a window up to that size draws it anew instead of enlarging its pixels.
const MIN_SIDE: f32 = 3840.0;

/// The system fonts, loaded once by the first drawing whose text needs a font.
static FONTS: LazyLock<FontdbResolver> = LazyLock::new(FontdbResolver::system);

fn reason(error: usvg::Error) -> String {
    match error {
        usvg::Error::ElementsLimitReached => TOO_LARGE.into(),
        _ => DAMAGED.into(),
    }
}

fn options(path: &Path) -> Options {
    Options { resources_dir: path.parent().map(Path::to_path_buf), ..Options::default() }
}

/// The size of the frame a drawing is drawn into and the scale from its own units to it.
fn layout(tree: &Tree) -> Result<(u32, u32, f32), String> {
    let size = tree.size();
    let scale = (MIN_SIDE / size.width().max(size.height())).max(1.0);
    let scaled = size.scale_by(scale).ok_or(DAMAGED)?.to_int_size();
    Ok((scaled.width(), scaled.height(), scale))
}

/// The size of the frame without loading fonts: text does not change the size of a drawing.
pub fn probe(bytes: &[u8], path: &Path) -> Result<(u32, u32), String> {
    let tree = Tree::from_data(bytes, &options(path), &Resolvers::default()).map_err(reason)?;
    let (width, height, _) = layout(&tree)?;
    Ok((width, height))
}

pub fn decode(bytes: &[u8], path: &Path) -> Result<Frame, String> {
    let resolvers = Resolvers { font: &*FONTS, ..Resolvers::default() };
    let tree = Tree::from_data(bytes, &options(path), &resolvers).map_err(reason)?;
    let (width, height, scale) = layout(&tree)?;
    // A filter reads pixels around the ones it writes and is sized by the whole canvas, so a
    // drawing with filters is drawn in one piece; any other drawing is drawn in bands on all cores.
    let bands = if tree.filters().is_empty() { crate::render::cores() } else { 1 };
    let data = draw(&tree, width, height, scale, bands)?;
    Ok(Frame { width, height, channels: 4, data, delay_ms: 0 })
}

/// Draws the tree at `scale` into straight RGBA of `width` x `height`, in up to `bands` bands.
fn draw(tree: &Tree, width: u32, height: u32, scale: f32, bands: usize) -> Result<Vec<u8>, String> {
    let row = width as usize * 4;
    let mut data = vec![0u8; row.checked_mul(height as usize).ok_or(TOO_LARGE)?];
    let band_rows = (height as usize).div_ceil(bands.clamp(1, height.max(1) as usize));
    let transform = Transform::from_scale(scale, scale);
    std::thread::scope(|scope| {
        for (index, band) in data.chunks_mut(band_rows * row).enumerate() {
            scope.spawn(move || draw_band(tree, transform, band, width, index * band_rows));
        }
    });
    Ok(data)
}

/// Draws the rows from `top` on into `band` and turns their premultiplied colour into straight colour.
fn draw_band(tree: &Tree, transform: Transform, band: &mut [u8], width: u32, top: usize) {
    let rows = (band.len() / (width as usize * 4)) as u32;
    let Some(mut pixmap) = PixmapMut::from_bytes(band, width, rows) else { return };
    resvg::render(tree, transform.post_translate(0.0, -(top as f32)), &mut pixmap);
    demultiply(band);
}

/// Straight colour from premultiplied colour, rounded to the nearest value as tiny-skia rounds it.
fn demultiply(data: &mut [u8]) {
    for pixel in data.chunks_exact_mut(4) {
        let alpha = pixel[3];
        if alpha != 255 && alpha != 0 {
            let alpha = u32::from(alpha);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 510 + alpha) / (alpha * 2)) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
        <rect x="0" y="0" width="50" height="50" fill="#ff0000"/></svg>"##;

    fn pixel(frame: &Frame, x: u32, y: u32) -> &[u8] {
        let start = ((y * frame.width + x) * 4) as usize;
        &frame.data[start..start + 4]
    }

    #[test]
    fn a_small_drawing_is_drawn_with_its_longer_side_at_min_side() {
        let frame = decode(SQUARE, Path::new("square.svg")).unwrap();
        assert_eq!((frame.width, frame.height, frame.channels), (3840, 1920, 4));
        assert_eq!(probe(SQUARE, Path::new("square.svg")).unwrap(), (3840, 1920));
        assert_eq!(pixel(&frame, 100, 100), [255, 0, 0, 255]);
        assert_eq!(pixel(&frame, 3000, 100), [0, 0, 0, 0]);
    }

    #[test]
    fn a_large_drawing_keeps_its_size() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="5000" height="10"/>"##;
        assert_eq!(probe(svg, Path::new("wide.svg")).unwrap(), (5000, 10));
    }

    #[test]
    fn half_covered_edges_keep_their_colour() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="3840" height="1">
            <rect x="0.5" y="0" width="1" height="1" fill="#204080"/></svg>"##;
        let frame = decode(svg, Path::new("edge.svg")).unwrap();
        let edge = pixel(&frame, 0, 0);
        assert!((120..=135).contains(&edge[3]), "{edge:?}");
        assert!(edge[..3].iter().zip([0x20, 0x40, 0x80]).all(|(&got, want)| got.abs_diff(want) <= 2), "{edge:?}");
    }

    #[test]
    fn not_an_svg_is_damaged() {
        assert_eq!(probe(b"\x89PNG", Path::new("a.svg")).unwrap_err(), DAMAGED);
        assert_eq!(decode(b"<svg", Path::new("a.svg")).err().as_deref(), Some(DAMAGED));
    }

    const LAYERS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="97" height="61">
        <defs>
          <linearGradient id="g"><stop offset="0" stop-color="#f00" stop-opacity="0.2"/><stop offset="1" stop-color="#00f"/></linearGradient>
          <mask id="m"><circle cx="48" cy="30" r="25" fill="#fff" fill-opacity="0.6"/></mask>
          <clipPath id="c"><rect x="10" y="7" width="70" height="40" rx="9"/></clipPath>
          <pattern id="p" width="7" height="5" patternUnits="userSpaceOnUse"><rect width="3" height="3" fill="#0a0"/></pattern>
        </defs>
        <rect width="97" height="61" fill="url(#g)"/>
        <g opacity="0.5" clip-path="url(#c)"><rect width="97" height="61" fill="url(#p)"/></g>
        <g mask="url(#m)"><path d="M0 0 L97 61 L0 61 Z" fill="#fc0" stroke="#000" stroke-width="1.3"/></g>
        <text x="5" y="55" font-family="sans-serif" font-size="9">Bands 1/3</text></svg>"##;

    /// The mean difference per byte from a drawing at four times the size, averaged down.
    fn error_against_fine(tree: &Tree, scale: f32, bands: usize) -> (f64, f64) {
        let size = tree.size().scale_by(scale).unwrap().to_int_size();
        let (width, height) = (size.width(), size.height());
        let fine = draw(tree, width * 4, height * 4, scale * 4.0, 1).unwrap();
        let coarse = draw(tree, width, height, scale, bands).unwrap();
        let mut total = 0.0;
        let mut worst = 0.0f64;
        for y in 0..height as usize {
            for x in 0..width as usize {
                for channel in 0..4 {
                    let mut sum = 0u32;
                    for dy in 0..4 {
                        for dx in 0..4 {
                            sum += u32::from(fine[(((y * 4 + dy) * width as usize * 4) + x * 4 + dx) * 4 + channel]);
                        }
                    }
                    let mean = f64::from(sum) / 16.0;
                    let error = (mean - f64::from(coarse[(y * width as usize + x) * 4 + channel])).abs();
                    total += error;
                    worst = worst.max(error);
                }
            }
        }
        (total / f64::from(width * height * 4), worst)
    }

    #[test]
    fn bands_draw_as_well_as_one_piece() {
        let resolvers = Resolvers { font: &*FONTS, ..Resolvers::default() };
        let tree = Tree::from_data(LAYERS, &Options::default(), &resolvers).unwrap();
        let one = error_against_fine(&tree, 6.0, 1);
        let bands = error_against_fine(&tree, 6.0, 16);
        println!("error against the fine drawing (mean, worst): one piece {one:?}, 16 bands {bands:?}");
        assert!(bands.0 <= one.0 * 1.1 && bands.1 <= one.1 + 8.0, "one piece {one:?}, bands {bands:?}");
    }

    #[test]
    #[ignore = "measures time; run with PIXELVIEW_SVG=<file> --ignored --nocapture"]
    fn measure_decode_svg() {
        let path = std::path::PathBuf::from(std::env::var("PIXELVIEW_SVG").unwrap());
        let bytes = std::fs::read(&path).unwrap();
        let time = |f: &dyn Fn()| {
            let start = std::time::Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        };
        let first = time(&|| drop(decode(&bytes, &path).unwrap()));
        let probe_ms = time(&|| {
            probe(&bytes, &path).unwrap();
        });
        let mut runs: Vec<f64> = (0..13).map(|_| time(&|| drop(decode(&bytes, &path).unwrap()))).skip(2).collect();
        runs.sort_by(f64::total_cmp);
        println!("first decode {first:.2} ms, probe {probe_ms:.2} ms, later decode median {:.2} ms, min {:.2}, max {:.2}, {} runs",
            runs[runs.len() / 2], runs[0], runs[runs.len() - 1], runs.len());
    }
}
