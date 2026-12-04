use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use image::metadata::Orientation;
use image::{GenericImageView, ImageReader, RgbaImage};
use little_exif::exif_tag::ExifTag;
use little_exif::metadata::Metadata;

use super::*;
use crate::save_exif;

struct Work(PathBuf);

impl Work {
    fn new(name: &str) -> Work {
        let folder = std::env::temp_dir().join(format!("pixelview-save-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Work(folder)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn copy(&self, image: &str, name: &str) -> PathBuf {
        self.file(name, &sample(image))
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample(image: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/save").join(image)).unwrap()
}

fn turn(start: u16, clockwise: bool) -> Orient {
    let start = Orient::from_exif(start);
    if clockwise { start.rotated_cw() } else { start.rotated_ccw() }
}

fn rotate(path: &Path, start: u16, clockwise: bool) -> Result<Saved, String> {
    save(&SaveRequest {
        path,
        file_orient: Orient::from_exif(start),
        view_orient: turn(start, clockwise),
        adjust: Adjust::default(),
    })
}

const TONE: Adjust = Adjust { brightness: 30, contrast: -20, invert: true };

fn rotate_and_adjust(path: &Path, start: u16, clockwise: bool) -> Result<Saved, String> {
    save(&SaveRequest { path, file_orient: Orient::from_exif(start), view_orient: turn(start, clockwise), adjust: TONE })
}

/// What the image crate reads: the stored pixels and the orientation of the file.
fn read(path: &Path) -> (DynamicImage, u8) {
    let mut decoder = ImageReader::open(path).unwrap().with_guessed_format().unwrap().into_decoder().unwrap();
    let orientation = decoder.orientation().unwrap().to_exif();
    (DynamicImage::from_decoder(decoder).unwrap(), orientation)
}

fn oriented(image: &DynamicImage, orientation: u16) -> DynamicImage {
    let mut image = image.clone();
    image.apply_orientation(Orientation::from_exif(orientation as u8).unwrap());
    image
}

/// The picture the viewer shows after the turn, built with the operations of the image crate alone.
fn expected(stored: &DynamicImage, start: u16, clockwise: bool) -> DynamicImage {
    let shown = oriented(stored, start);
    if clockwise { shown.rotate90() } else { shown.rotate270() }
}

/// The EXIF value of `start` followed by the turn, found by trying the eight orientations of the image crate.
fn exif_after(start: u16, clockwise: bool) -> u16 {
    let probe = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8, y as u8, 0, 255])));
    let target = expected(&probe, start, clockwise);
    (1..=8).find(|value| oriented(&probe, *value) == target).unwrap()
}

fn adjusted_16(value: u16) -> u16 {
    (TONE.map(f64::from(value) / 65535.0) * 65535.0).round() as u16
}

/// The adjustments applied to the colour channels and not to alpha: through the table at 8 bits, with the curve
/// itself at 16 bits.
fn adjusted(image: &DynamicImage) -> DynamicImage {
    let table = TONE.lut();
    let mut image = image.clone();
    match &mut image {
        DynamicImage::ImageRgb8(buffer) => buffer.iter_mut().for_each(|value| *value = table[usize::from(*value)]),
        DynamicImage::ImageLuma8(buffer) => buffer.iter_mut().for_each(|value| *value = table[usize::from(*value)]),
        DynamicImage::ImageLumaA8(buffer) => buffer.pixels_mut().for_each(|pixel| pixel.0[0] = table[usize::from(pixel.0[0])]),
        DynamicImage::ImageRgba8(buffer) => {
            buffer.pixels_mut().for_each(|pixel| pixel.0[..3].iter_mut().for_each(|value| *value = table[usize::from(*value)]));
        }
        DynamicImage::ImageLuma16(buffer) => buffer.iter_mut().for_each(|value| *value = adjusted_16(*value)),
        DynamicImage::ImageRgb16(buffer) => buffer.iter_mut().for_each(|value| *value = adjusted_16(*value)),
        DynamicImage::ImageRgba16(buffer) => {
            buffer.pixels_mut().for_each(|pixel| pixel.0[..3].iter_mut().for_each(|value| *value = adjusted_16(*value)));
        }
        other => panic!("no expectation for {:?}", other.color()),
    }
    image
}

/// Compares two pictures without printing their pixels on failure.
fn same(left: &DynamicImage, right: &DynamicImage, what: &str) {
    assert_eq!((left.dimensions(), left.color()), (right.dimensions(), right.color()), "{what}: size and colour type");
    assert!(left.as_bytes() == right.as_bytes(), "{what}: pixels differ, mean difference {}", mean_difference(left, right));
}

fn mean_difference(left: &DynamicImage, right: &DynamicImage) -> f64 {
    let (left, right) = (left.to_rgba8(), right.to_rgba8());
    assert_eq!(left.dimensions(), right.dimensions());
    let sum: u64 = left.iter().zip(right.iter()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    sum as f64 / left.len() as f64
}

fn exif_orientation(path: &Path) -> Option<u16> {
    let metadata = Metadata::new_from_path(path).ok()?;
    match metadata.get_tag(&ExifTag::Orientation(Vec::new())).next()? {
        ExifTag::Orientation(values) => values.first().copied(),
        _ => None,
    }
}

fn exif_make(path: &Path) -> Option<String> {
    let metadata = Metadata::new_from_path(path).ok()?;
    match metadata.get_tag(&ExifTag::Make(String::new())).next()? {
        ExifTag::Make(make) => Some(make.trim_end_matches('\0').to_string()),
        _ => None,
    }
}

type Description = HashMap<String, String>;

/// Reads the files with Pillow. None if python3 or Pillow is not installed.
fn pillow(paths: &[&Path]) -> Option<Vec<Description>> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/save_read.py");
    let output = Command::new("python3").arg("-I").arg(script).args(paths).output().ok()?;
    let errors = String::from_utf8_lossy(&output.stderr);
    if errors.contains("No module named") {
        eprintln!("second reader Pillow is not installed");
        return None;
    }
    assert!(output.status.success(), "Pillow cannot read {paths:?}: {errors}");
    let text = String::from_utf8(output.stdout).unwrap();
    let files: Vec<Description> = text
        .split("---\n")
        .filter(|block| !block.is_empty())
        .map(|block| block.lines().filter_map(|line| line.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect())
        .collect();
    assert_eq!(files.len(), paths.len());
    Some(files)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|at| u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).unwrap()).collect()
}

fn pillow_image(description: &Description, key: &str) -> DynamicImage {
    let size_key = if key == "shown" { "shown_size" } else { "size" };
    let (width, height) = description[size_key].split_once('x').unwrap();
    let buffer = RgbaImage::from_raw(width.parse().unwrap(), height.parse().unwrap(), from_hex(&description[key]));
    DynamicImage::ImageRgba8(buffer.unwrap())
}

/// Reads an AVIF file with avifdec of libavif, which applies irot and imir. None if avifdec is not installed.
fn avifdec(path: &Path) -> Option<DynamicImage> {
    let png = path.with_extension("avifdec.png");
    let output = Command::new("avifdec").arg(path).arg(&png).output().ok()?;
    assert!(output.status.success(), "avifdec cannot read {path:?}: {}", String::from_utf8_lossy(&output.stderr));
    let image = image::open(&png).unwrap();
    fs::remove_file(png).unwrap();
    Some(image)
}

/// Reads one EXIF tag with exiv2, for example Exif.Image.Orientation. The outer None: exiv2 is not installed.
fn exiv2(path: &Path, key: &str) -> Option<Option<String>> {
    let output = Command::new("exiv2").args(["-q", "-K", key, "-Pv"]).arg(path).output().ok()?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Some((!value.is_empty()).then_some(value))
}

/// Reads 16-bit samples with ImageMagick. None if magick is not installed.
fn magick_16(path: &Path, map: &str) -> Option<Vec<u16>> {
    let output = Command::new("magick").arg(path).args(["-depth", "16", "-endian", "LSB"]).arg(format!("{map}:-")).output().ok()?;
    assert!(output.status.success(), "magick cannot read {path:?}");
    Some(output.stdout.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect())
}

fn put(out: &mut Vec<u8>, value: u32, size: usize, big: bool) {
    let bytes = value.to_be_bytes();
    if big {
        out.extend_from_slice(&bytes[4 - size..]);
    } else {
        out.extend(bytes[4 - size..].iter().rev());
    }
}

/// An EXIF block in the given byte order with a maker name, an Exif sub-IFD and a thumbnail IFD.
fn exif_block(big: bool, orientation: Option<u16>) -> Vec<u8> {
    let mut out = if big { b"MM\0\x2a".to_vec() } else { b"II\x2a\0".to_vec() };
    put(&mut out, 8, 4, big);
    let count = 2 + u32::from(orientation.is_some());
    let end = 8 + 2 + count * 12 + 4;
    let (make, date) = (b"pixelview test\0", b"2026:01:02 03:04:05\0");
    let (make_at, sub_at) = (end, end + make.len() as u32);
    let date_at = sub_at + 2 + 12 + 4;
    let thumbnail_at = date_at + date.len() as u32;
    put(&mut out, count, 2, big);
    for (tag, kind, number, value) in [(0x010F, 2, make.len() as u32, make_at), (0x0112, 3, 1, 0), (0x8769, 4, 1, sub_at)] {
        if tag == 0x0112 {
            let Some(orientation) = orientation else { continue };
            put(&mut out, tag, 2, big);
            put(&mut out, kind, 2, big);
            put(&mut out, number, 4, big);
            put(&mut out, u32::from(orientation), 2, big);
            put(&mut out, 0, 2, big);
        } else {
            put(&mut out, tag, 2, big);
            put(&mut out, kind, 2, big);
            put(&mut out, number, 4, big);
            put(&mut out, value, 4, big);
        }
    }
    put(&mut out, thumbnail_at, 4, big);
    out.extend_from_slice(make);
    put(&mut out, 1, 2, big);
    for value in [0x9003, 2] {
        put(&mut out, value, 2, big);
    }
    put(&mut out, date.len() as u32, 4, big);
    put(&mut out, date_at, 4, big);
    put(&mut out, 0, 4, big);
    out.extend_from_slice(date);
    put(&mut out, 1, 2, big);
    for value in [0x0103, 3] {
        put(&mut out, value, 2, big);
    }
    put(&mut out, 1, 4, big);
    put(&mut out, 6, 2, big);
    put(&mut out, 0, 2, big);
    put(&mut out, 0, 4, big);
    out
}

/// The JPEG file with the EXIF block behind its JFIF segment.
fn jpeg_with_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    assert_eq!(jpeg[2..4], [0xFF, 0xE0]);
    let at = 4 + usize::from(u16::from_be_bytes([jpeg[4], jpeg[5]]));
    let mut out = jpeg[..at].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&(tiff.len() as u16 + 8).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&jpeg[at..]);
    out
}

/// The header segments of a JPEG file as (marker, payload), and the bytes from the first scan to the end.
fn jpeg_parts(jpeg: &[u8]) -> (Vec<(u8, Vec<u8>)>, Vec<u8>) {
    let mut segments = Vec::new();
    let mut at = 2;
    while jpeg[at + 1] != 0xDA {
        let end = at + 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        segments.push((jpeg[at + 1], jpeg[at + 4..end].to_vec()));
        at = end;
    }
    (segments, jpeg[at..].to_vec())
}

fn is_exif(segment: &(u8, Vec<u8>)) -> bool {
    segment.0 == 0xE1 && segment.1.starts_with(b"Exif\0\0")
}

fn differing_bytes(left: &[u8], right: &[u8]) -> usize {
    assert_eq!(left.len(), right.len());
    left.iter().zip(right).filter(|(a, b)| a != b).count()
}

struct Case {
    original: PathBuf,
    saved: PathBuf,
    start: u16,
    clockwise: bool,
}

/// Pillow decodes the original and the saved file; the saved one, oriented by its tag, must show the turned original.
fn check_turns_with_pillow(cases: &[Case]) {
    let paths: Vec<&Path> = cases.iter().flat_map(|case| [case.original.as_path(), case.saved.as_path()]).collect();
    let Some(descriptions) = pillow(&paths) else { return };
    for (case, pair) in cases.iter().zip(descriptions.chunks_exact(2)) {
        let wanted = expected(&pillow_image(&pair[0], "stored0"), case.start, case.clockwise);
        same(&pillow_image(&pair[1], "shown"), &wanted, &format!("Pillow: {:?}", case.saved));
        assert_eq!(pair[1]["stored0"], pair[0]["stored0"], "Pillow: stored pixels of {:?}", case.saved);
        for key in ["icc", "xmp", "comment", "frames", "durations", "loop"] {
            assert_eq!(pair[1][key], pair[0][key], "Pillow: {key} of {:?}", case.saved);
        }
    }
}

#[test]
fn jpeg_rotation_sets_only_the_tag() {
    let work = Work::new("jpeg-tag");
    let plain = sample("quality_75.jpg");
    let mut cases = Vec::new();
    let mut variants: Vec<(String, Vec<u8>, u16)> = vec![("plain".into(), plain.clone(), 1)];
    for big in [false, true] {
        variants.push((format!("untagged-{big}"), jpeg_with_exif(&plain, &exif_block(big, None)), 1));
        for start in 1..=8 {
            variants.push((format!("tagged-{big}-{start}"), jpeg_with_exif(&plain, &exif_block(big, Some(start))), start));
        }
    }
    variants.push(("pillow".into(), sample("metadata.jpg"), 6));
    variants.push(("progressive".into(), sample("progressive_420.jpg"), 1));
    for (name, bytes, start) in &variants {
        for clockwise in [true, false] {
            let original = work.file(&format!("{name}-original.jpg"), bytes);
            let saved = work.file(&format!("{name}-{clockwise}.jpg"), bytes);
            assert_eq!(rotate(&saved, *start, clockwise), Ok(Saved::OrientationTag), "{name}");
            let after = fs::read(&saved).unwrap();
            let wanted = exif_after(*start, clockwise);

            let (stored_before, _) = read(&original);
            let (stored_after, orientation) = read(&saved);
            assert_eq!(u16::from(orientation), wanted, "{name}: orientation read by the image crate");
            same(&oriented(&stored_after, wanted), &expected(&stored_before, *start, clockwise), name);
            assert_eq!(exif_orientation(&saved), Some(wanted), "{name}: orientation read by little_exif");

            let (segments_before, scan_before) = jpeg_parts(bytes);
            let (segments_after, scan_after) = jpeg_parts(&after);
            assert_eq!(scan_after, scan_before, "{name}: image data");
            let others = |segments: &[(u8, Vec<u8>)]| segments.iter().filter(|s| !is_exif(s)).cloned().collect::<Vec<_>>();
            assert_eq!(others(&segments_after), others(&segments_before), "{name}: other segments");
            assert_eq!(segments_after.iter().filter(|segment| is_exif(segment)).count(), 1, "{name}");
            if name.starts_with("tagged") || name == "pillow" {
                assert!(differing_bytes(bytes, &after) <= 2, "{name}: bytes changed beyond the tag");
            }
            if name != "plain" && name != "progressive" {
                assert_eq!(exif_make(&saved).as_deref(), Some("pixelview test"), "{name}: other tag");
            }
            cases.push(Case { original, saved, start: *start, clockwise });
        }
    }
    check_turns_with_pillow(&cases);
    if let Some(descriptions) = pillow(&cases.iter().map(|case| case.saved.as_path()).collect::<Vec<_>>()) {
        for (case, description) in cases.iter().zip(&descriptions) {
            assert_eq!(description["orientation"], exif_after(case.start, case.clockwise).to_string(), "{:?}", case.saved);
            let name = case.saved.file_name().unwrap().to_str().unwrap();
            if name.starts_with("pillow") {
                assert_eq!(description["dpi"], "(300, 150)", "{name}");
            }
            if !name.starts_with("plain") && !name.starts_with("progressive") {
                assert_eq!(description["make"], "pixelview test", "{name}");
                assert_eq!(description["datetime"], "2026:01:02 03:04:05", "{name}");
            }
        }
    }
}

fn webp_parts(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize, file.len() - 8, "RIFF size");
    let mut parts = Vec::new();
    let mut at = 12;
    while at < file.len() {
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        parts.push((String::from_utf8_lossy(&file[at..at + 4]).into_owned(), file[at + 8..at + 8 + size].to_vec()));
        at += 8 + size + size % 2;
    }
    parts
}

#[test]
fn lossy_webp_rotation_sets_only_the_tag() {
    let work = Work::new("webp-tag");
    let mut files: Vec<(String, u16)> =
        vec![("lossy.webp".into(), 1), ("lossy_alpha.webp".into(), 1), ("lossy_metadata.webp".into(), 8), ("animated_lossy.webp".into(), 1)];
    files.extend((1..=8).map(|start| (format!("lossy_exif_{start}.webp"), start)));
    let mut cases = Vec::new();
    for (name, start) in &files {
        for clockwise in [true, false] {
            let original = work.copy(name, &format!("original-{name}"));
            let saved = work.copy(name, &format!("{clockwise}-{name}"));
            assert_eq!(rotate(&saved, *start, clockwise), Ok(Saved::OrientationTag), "{name}");
            let wanted = exif_after(*start, clockwise);

            let (stored_before, _) = read(&original);
            let (stored_after, orientation) = read(&saved);
            assert_eq!(u16::from(orientation), wanted, "{name}: orientation read by the image crate");
            same(&stored_after, &stored_before, &format!("{name}: stored pixels"));
            assert_eq!(exif_orientation(&saved), Some(wanted), "{name}: orientation read by little_exif");

            let image_data = |file: &[u8]| {
                webp_parts(file).into_iter().filter(|(id, _)| !matches!(id.as_str(), "VP8X" | "EXIF")).collect::<Vec<_>>()
            };
            let after = fs::read(&saved).unwrap();
            assert_eq!(image_data(&after), image_data(&sample(name)), "{name}: image data and other chunks");
            let ids: Vec<String> = webp_parts(&after).into_iter().map(|(id, _)| id).collect();
            assert_eq!(ids[0], "VP8X", "{name}");
            assert_eq!(ids.iter().filter(|id| *id == "EXIF").count(), 1, "{name}");
            cases.push(Case { original, saved, start: *start, clockwise });
        }
    }
    check_turns_with_pillow(&cases);
    if let Some(descriptions) = pillow(&cases.iter().map(|case| case.saved.as_path()).collect::<Vec<_>>()) {
        for (case, description) in cases.iter().zip(&descriptions) {
            assert_eq!(description["orientation"], exif_after(case.start, case.clockwise).to_string(), "{:?}", case.saved);
            if case.saved.to_str().unwrap().contains("exif") || case.saved.to_str().unwrap().contains("metadata") {
                assert_eq!(description["make"], "pixelview test", "{:?}", case.saved);
                assert_eq!(description["datetime"], "2026:01:02 03:04:05", "{:?}", case.saved);
            }
        }
    }
}

fn top_boxes(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut parts = Vec::new();
    let mut at = 0;
    while at < file.len() {
        let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        parts.push((String::from_utf8_lossy(&file[at + 4..at + 8]).into_owned(), file[at..at + size].to_vec()));
        at += size;
    }
    parts
}

/// An AVIF file as the image crate writes it (ravif), whose layout differs from the one of libavif.
fn ravif_file() -> Vec<u8> {
    let (image, _) = read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/save/rgb8.png"));
    let mut encoded = Vec::new();
    AvifEncoder::new_with_speed_quality(&mut encoded, 10, 90)
        .write_image(image.as_bytes(), image.width(), image.height(), image.color().into())
        .unwrap();
    encoded
}

#[test]
fn avif_rotation_sets_the_tag_and_the_transforms() {
    let work = Work::new("avif-tag");
    let mut files: Vec<(String, Vec<u8>, u16)> = [
        ("lossless.avif", 1),
        ("lossless_alpha.avif", 1),
        ("lossless_irot_imir.avif", 5),
        ("lossless_exif_without_orientation.avif", 1),
        ("pillow_metadata.avif", 3),
        ("lossy.avif", 1),
        ("lossy_10_bit.avif", 1),
        ("grid.avif", 1),
        ("animated.avif", 1),
    ]
    .iter()
    .map(|(name, start)| (name.to_string(), sample(name), *start))
    .collect();
    files.extend((1..=8).map(|start| (format!("lossless_exif_{start}.avif"), sample(&format!("lossless_exif_{start}.avif")), start)));
    files.push(("ravif.avif".into(), ravif_file(), 1));
    let mut cases = Vec::new();
    for (name, bytes, start) in &files {
        for clockwise in [true, false] {
            let original = work.file(&format!("original-{name}"), bytes);
            let saved = work.file(&format!("{clockwise}-{name}"), bytes);
            assert_eq!(rotate(&saved, *start, clockwise), Ok(Saved::OrientationTag), "{name}");
            let wanted = exif_after(*start, clockwise);
            if let Some(orientation) = exiv2(&saved, "Exif.Image.Orientation") {
                assert_eq!(orientation, Some(wanted.to_string()), "{name}: orientation tag read by exiv2");
                assert_eq!(exiv2(&saved, "Exif.Image.Make"), exiv2(&original, "Exif.Image.Make"), "{name}: other tag");
            }

            match image::open(&original) {
                Ok(before) => same(&read(&saved).0, &before, &format!("{name}: stored pixels read by the image crate")),
                Err(error) => eprintln!("the image crate cannot read the original {name}: {error}"),
            }
            if let (Some(before), Some(after)) = (avifdec(&original), avifdec(&saved)) {
                let turned = if clockwise { before.rotate90() } else { before.rotate270() };
                same(&after, &turned, &format!("{name}: picture read by avifdec"));
            }
            let after = fs::read(&saved).unwrap();
            let data = |file: &[u8]| {
                top_boxes(file).into_iter().filter(|(kind, _)| kind != "meta" && kind != "moov").collect::<Vec<_>>()
            };
            let (data_before, data_after) = (data(bytes), data(&after));
            let changed: usize = data_before.iter().zip(&data_after).map(|(old, new)| differing_bytes(&old.1, &new.1)).sum();
            assert!(changed <= 2, "{name}: {changed} bytes changed in the image data and the other boxes");
            assert!(data_after[data_before.len()..].iter().all(|(kind, raw)| kind == "mdat" && raw.len() < 300), "{name}");
            cases.push(Case { original, saved, start: *start, clockwise });
        }
    }
    let paths: Vec<&Path> = cases.iter().flat_map(|case| [case.original.as_path(), case.saved.as_path()]).collect();
    if let Some(descriptions) = pillow(&paths) {
        for (case, pair) in cases.iter().zip(descriptions.chunks_exact(2)) {
            let wanted = exif_after(case.start, case.clockwise);
            assert_eq!(pair[1]["orientation"], wanted.to_string(), "Pillow: transforms of {:?}", case.saved);
            let wanted_picture = expected(&pillow_image(&pair[0], "stored0"), case.start, case.clockwise);
            same(&pillow_image(&pair[1], "shown"), &wanted_picture, &format!("Pillow: {:?}", case.saved));
            for key in ["icc", "xmp", "frames", "durations", "make", "datetime"] {
                assert_eq!(pair[1][key], pair[0][key], "Pillow: {key} of {:?}", case.saved);
            }
        }
    }
}

fn rgba16_png() -> Vec<u8> {
    let buffer = image::ImageBuffer::<image::Rgba<u16>, Vec<u16>>::from_fn(23, 17, |x, y| {
        image::Rgba([(x * 2801 + y * 3) as u16, (y * 3803 + x) as u16, ((x + y) * 1607) as u16, 65535 - (x * y * 181) as u16])
    });
    let mut encoded = Vec::new();
    DynamicImage::ImageRgba16(buffer).write_with_encoder(PngEncoder::new(&mut encoded)).unwrap();
    encoded
}

fn samples_16(image: &DynamicImage) -> Vec<u16> {
    match image {
        DynamicImage::ImageLuma16(buffer) => buffer.as_raw().clone(),
        DynamicImage::ImageRgb16(buffer) => buffer.as_raw().clone(),
        DynamicImage::ImageRgba16(buffer) => buffer.as_raw().clone(),
        other => panic!("not 16-bit: {:?}", other.color()),
    }
}

fn magick_map(image: &DynamicImage) -> Option<&'static str> {
    match image.color() {
        ColorType::L16 => Some("gray"),
        ColorType::Rgb16 => Some("rgb"),
        ColorType::Rgba16 => Some("rgba"),
        _ => None,
    }
}

fn lossless_files() -> Vec<(String, Vec<u8>, u16)> {
    let mut files: Vec<(String, Vec<u8>, u16)> = [
        ("rgb8.png", 1),
        ("dpi.png", 1),
        ("metadata.png", 5),
        ("palette.png", 1),
        ("gray_alpha.png", 1),
        ("gray16.png", 1),
        ("rgb.bmp", 1),
        ("palette.bmp", 1),
        ("lzw_metadata.tif", 1),
        ("rgba.tif", 1),
        ("exif_folders.tif", 7),
        ("gray16.tif", 1),
        ("gray16_big_endian.tif", 1),
        ("rgb16_orientation_6.tif", 6),
        ("lossless.webp", 1),
        ("lossless_metadata.webp", 3),
        ("still_alpha.gif", 1),
    ]
    .iter()
    .map(|(name, start)| (name.to_string(), sample(name), *start))
    .collect();
    files.push(("rgba16.png".into(), rgba16_png(), 1));
    files
}

fn swapped(dpi: &str) -> String {
    let (x, y) = dpi.trim_matches(['(', ')']).split_once(", ").unwrap();
    format!("({y}, {x})")
}

/// Saves every lossless file with a turn in both directions, with or without the adjustments, and compares the
/// written file with the turned and adjusted original: read by the image crate, by Pillow and by ImageMagick.
fn check_lossless(work: &Work, adjust: bool) {
    let mut cases = Vec::new();
    for (name, bytes, start) in &lossless_files() {
        for clockwise in [true, false] {
            let original = work.file(&format!("original-{name}"), bytes);
            let saved = work.file(&format!("{clockwise}-{name}"), bytes);
            let result = if adjust { rotate_and_adjust(&saved, *start, clockwise) } else { rotate(&saved, *start, clockwise) };
            assert_eq!(result, Ok(Saved::Pixels), "{name}");
            let (stored_before, orientation_before) = read(&original);
            let (stored_after, orientation_after) = read(&saved);
            assert_eq!(u16::from(orientation_before), *start, "{name}: the test names the orientation of the file");
            assert_eq!(orientation_after, 1, "{name}: orientation read by the image crate");
            let mut wanted = expected(&stored_before, *start, clockwise);
            if adjust {
                wanted = adjusted(&wanted);
            }
            same(&stored_after, &wanted, name);
            let after = fs::read(&saved).unwrap();
            assert_eq!(image::guess_format(&after).unwrap(), image::guess_format(bytes).unwrap(), "{name}: format");
            if let Some(orientation) = exiv2(&saved, "Exif.Image.Orientation") {
                assert!(matches!(orientation.as_deref(), None | Some("1")), "{name}: orientation tag {orientation:?} read by exiv2");
            }
            if name == "exif_folders.tif" {
                for key in ["Exif.Image.Make", "Exif.Photo.DateTimeOriginal", "Exif.Iop.InteroperabilityIndex", "Exif.GPSInfo.GPSLatitudeRef"] {
                    let Some(kept) = exiv2(&saved, key) else { break };
                    assert!(kept.is_some() && kept == exiv2(&original, key).unwrap(), "{name}: {key} read by exiv2: {kept:?}");
                }
            }
            if let Some(map) = magick_map(&wanted)
                && let Some(samples) = magick_16(&saved, map)
            {
                assert!(samples == samples_16(&wanted), "{name}: 16-bit samples read by ImageMagick");
            }
            cases.push(Case { original, saved, start: *start, clockwise });
        }
    }
    let paths: Vec<&Path> = cases.iter().flat_map(|case| [case.original.as_path(), case.saved.as_path()]).collect();
    let Some(descriptions) = pillow(&paths) else { return };
    for (case, pair) in cases.iter().zip(descriptions.chunks_exact(2)) {
        let name = case.saved.file_name().unwrap().to_str().unwrap();
        // Pillow reduces 16-bit samples to 8 bits; ImageMagick has compared these files above.
        let color = read(&case.original).0.color();
        if color.bytes_per_pixel() > color.channel_count() {
            continue;
        }
        // Pillow turns the pixels of a TIFF file by its orientation tag when it loads them.
        let start = if pair[0]["format"] == "TIFF" { 1 } else { case.start };
        let mut wanted = expected(&pillow_image(&pair[0], "stored0"), start, case.clockwise);
        if adjust {
            wanted = adjusted(&wanted);
        }
        same(&pillow_image(&pair[1], "shown"), &wanted, &format!("Pillow: {name}"));
        assert!(matches!(pair[1]["orientation"].as_str(), "None" | "1"), "Pillow: orientation of {name}");
        for key in ["format", "icc", "xmp", "make", "datetime", "title", "description"] {
            assert_eq!(pair[1][key], pair[0][key], "Pillow: {key} of {name}");
        }
        if (name.contains("metadata") || name.contains("dpi")) && !name.ends_with("webp") {
            let transposed = turn(case.start, case.clockwise).transpose;
            let wanted = if transposed { swapped(&pair[0]["dpi"]) } else { pair[0]["dpi"].clone() };
            assert_eq!(pair[1]["dpi"], wanted, "Pillow: resolution of {name}");
        }
    }
}

#[test]
fn lossless_rotation_writes_the_pixels() {
    check_lossless(&Work::new("lossless-rotation"), false);
}

#[test]
fn lossless_adjustments_write_the_pixels() {
    check_lossless(&Work::new("lossless-adjust"), true);
}

#[test]
fn sixteen_bit_adjustment_is_not_the_eight_bit_table() {
    let work = Work::new("deep");
    let path = work.file("rgba16.png", &rgba16_png());
    let (before, _) = read(&path);
    assert_eq!(rotate_and_adjust(&path, 1, true), Ok(Saved::Pixels));
    let (after, _) = read(&path);
    let table = TONE.lut();
    let coarse: Vec<u16> = samples_16(&before.rotate90())
        .chunks_exact(4)
        .flat_map(|pixel| {
            let color = |value: u16| u16::from(table[usize::from(value >> 8)]) * 257;
            [color(pixel[0]), color(pixel[1]), color(pixel[2]), pixel[3]]
        })
        .collect();
    let fine = samples_16(&after);
    let differing = fine.iter().zip(&coarse).filter(|(a, b)| a != b).count();
    assert!(differing > fine.len() / 2, "{differing} of {} samples differ from the 8-bit table", fine.len());
    let worst = fine.iter().zip(&coarse).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst < 2 * 257, "the 16-bit result is the same curve: worst distance {worst}");
}

fn gif_frames(path: &Path) -> Vec<(RgbaImage, (u32, u32))> {
    let decoder = GifDecoder::new(std::io::BufReader::new(fs::File::open(path).unwrap())).unwrap();
    let frames = decoder.into_frames().collect_frames().unwrap();
    frames.into_iter().map(|frame| (frame.buffer().clone(), frame.delay().numer_denom_ms())).collect()
}

#[test]
fn animated_gif_keeps_frames_delays_and_loop_count() {
    let work = Work::new("gif");
    let mut cases = Vec::new();
    for (name, loop_count) in [("animated.gif", Some(3)), ("animated_once.gif", None), ("animated_endless.gif", Some(0))] {
        for adjust in [false, true] {
            let original = work.copy(name, &format!("original-{name}"));
            let saved = work.copy(name, &format!("{adjust}-{name}"));
            let result = if adjust { rotate_and_adjust(&saved, 1, true) } else { rotate(&saved, 1, true) };
            assert_eq!(result, Ok(Saved::Pixels), "{name}");
            let (before, after) = (gif_frames(&original), gif_frames(&saved));
            assert_eq!(after.len(), 4, "{name}: frames");
            for (index, (old, new)) in before.iter().zip(&after).enumerate() {
                let mut wanted = DynamicImage::ImageRgba8(old.0.clone()).rotate90();
                if adjust {
                    wanted = adjusted(&wanted);
                }
                same(&DynamicImage::ImageRgba8(new.0.clone()), &wanted, &format!("{name}: frame {index}"));
                assert_eq!(new.1, old.1, "{name}: delay of frame {index}");
            }
            assert_eq!(save_gif::loop_count(&fs::read(&saved).unwrap()), loop_count, "{name}: loop count");
            cases.push((original, saved, adjust));
        }
    }
    let paths: Vec<&Path> = cases.iter().flat_map(|case| [case.0.as_path(), case.1.as_path()]).collect();
    let Some(descriptions) = pillow(&paths) else { return };
    for (case, pair) in cases.iter().zip(descriptions.chunks_exact(2)) {
        for key in ["format", "frames", "durations", "loop"] {
            assert_eq!(pair[1][key], pair[0][key], "Pillow: {key} of {:?}", case.1);
        }
        assert_eq!(pair[1]["durations"], "[50, 100, 150, 200]");
        for index in 0..4 {
            let mut wanted = pillow_image(&pair[0], &format!("stored{index}")).rotate90();
            if case.2 {
                wanted = adjusted(&wanted);
            }
            let key = format!("stored{index}");
            let (width, height) = pair[1]["size"].split_once('x').unwrap();
            let buffer = RgbaImage::from_raw(width.parse().unwrap(), height.parse().unwrap(), from_hex(&pair[1][&key])).unwrap();
            same(&DynamicImage::ImageRgba8(buffer), &wanted, &format!("Pillow: frame {index} of {:?}", case.1));
        }
    }
}

#[test]
fn ico_keeps_every_entry() {
    let work = Work::new("ico");
    for (name, sizes) in [("bitmaps.ico", vec![16, 32, 48]), ("pngs.ico", vec![32, 64])] {
        for adjust in [false, true] {
            let original = work.copy(name, &format!("original-{name}"));
            let saved = work.copy(name, &format!("{adjust}-{name}"));
            let result = if adjust { rotate_and_adjust(&saved, 1, false) } else { rotate(&saved, 1, false) };
            assert_eq!(result, Ok(Saved::Pixels), "{name}");
            let finish = |image: DynamicImage| if adjust { adjusted(&image.rotate270()) } else { image.rotate270() };
            same(&read(&saved).0, &finish(read(&original).0), &format!("{name}: largest entry"));
            let Some(descriptions) = pillow(&[&original, &saved]) else { continue };
            for size in &sizes {
                let entry = |description: &Description| {
                    let buffer = RgbaImage::from_raw(*size, *size, from_hex(&description[&format!("entry{size}x{size}")]));
                    DynamicImage::ImageRgba8(buffer.unwrap())
                };
                same(&entry(&descriptions[1]), &finish(entry(&descriptions[0])), &format!("Pillow: {name}: entry {size}"));
            }
            let count = |description: &Description| description.keys().filter(|key| key.starts_with("entry")).count();
            assert_eq!(count(&descriptions[1]), sizes.len(), "{name}: entries");
        }
    }
}

/// The quantization tables of a JPEG file by their number.
fn jpeg_tables(jpeg: &[u8]) -> HashMap<u8, Vec<u8>> {
    let mut tables = HashMap::new();
    for (marker, payload) in jpeg_parts(jpeg).0 {
        if marker == 0xDB {
            for table in payload.chunks_exact(65) {
                tables.insert(table[0], table[1..].to_vec());
            }
        }
    }
    tables
}

/// Largest mean difference per sample, of 255, between a picture and its lossy copy.
const LOSSY_TOLERANCE: f64 = 4.0;

#[test]
fn jpeg_adjustments_encode_with_the_quality_of_the_file() {
    let work = Work::new("jpeg-pixels");
    let files = [
        ("quality_30.jpg", 1),
        ("quality_75.jpg", 1),
        ("quality_95.jpg", 1),
        ("gray.jpg", 1),
        ("dpi.jpg", 1),
        ("progressive_420.jpg", 1),
        ("metadata.jpg", 6),
    ];
    for (name, start) in files {
        for clockwise in [true, false] {
            let original = work.copy(name, &format!("original-{name}"));
            let saved = work.copy(name, &format!("{clockwise}-{name}"));
            assert_eq!(rotate_and_adjust(&saved, start, clockwise), Ok(Saved::Pixels), "{name}");
            let (stored_before, _) = read(&original);
            let (stored_after, orientation) = read(&saved);
            assert_eq!(orientation, 1, "{name}: orientation read by the image crate");
            let wanted = adjusted(&expected(&stored_before, start, clockwise));
            assert_eq!(stored_after.color(), wanted.color(), "{name}");
            let difference = mean_difference(&stored_after, &wanted);
            let wrong = mean_difference(&stored_after, &wanted.rotate180());
            println!("{name} {clockwise}: mean difference {difference:.2}, to the picture turned by 180 degrees {wrong:.2}");
            assert!(difference < LOSSY_TOLERANCE, "{name}: mean difference {difference}");
            let (old_tables, new_tables) = (jpeg_tables(&sample(name)), jpeg_tables(&fs::read(&saved).unwrap()));
            assert_eq!(new_tables[&0], old_tables[&0], "{name}: luminance quantization table");
            if name != "gray.jpg" {
                assert_eq!(new_tables[&1], old_tables[&1], "{name}: chrominance quantization table");
            }
            if let Some(tag) = exiv2(&saved, "Exif.Image.Orientation") {
                assert!(matches!(tag.as_deref(), None | Some("1")), "{name}: orientation tag {tag:?} read by exiv2");
            }
            let Some(descriptions) = pillow(&[&original, &saved]) else { continue };
            let pillow_wanted = adjusted(&expected(&pillow_image(&descriptions[0], "stored0"), start, clockwise));
            let pillow_difference = mean_difference(&pillow_image(&descriptions[1], "shown"), &pillow_wanted);
            assert!(pillow_difference < LOSSY_TOLERANCE, "Pillow: {name}: mean difference {pillow_difference}");
            for key in ["format", "mode", "icc", "xmp", "comment", "make", "datetime"] {
                assert_eq!(descriptions[1][key], descriptions[0][key], "Pillow: {key} of {name}");
            }
            if name == "metadata.jpg" || name == "dpi.jpg" {
                let transposed = turn(start, clockwise).transpose;
                assert_eq!(descriptions[1]["dpi"], if transposed { "(150, 300)" } else { "(300, 150)" }, "{name}");
            }
        }
    }
}

#[test]
fn jpeg_quality_is_the_one_of_the_encoder() {
    let (image, _) = read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/save/rgb8.png"));
    for quality in 1..=100 {
        let mut encoded = Vec::new();
        image.write_with_encoder(JpegEncoder::new_with_quality(&mut encoded, quality)).unwrap();
        assert_eq!(save_jpeg::quality(&encoded), Some(quality));
    }
    for quality in [30, 75, 95] {
        assert_eq!(save_jpeg::quality(&sample(&format!("quality_{quality}.jpg"))), Some(quality), "written by Pillow");
    }
}

#[test]
fn lossy_webp_adjustments_write_lossless_webp() {
    let work = Work::new("webp-pixels");
    for (name, start) in [("lossy.webp", 1), ("lossy_alpha.webp", 1), ("lossy_metadata.webp", 8)] {
        let original = work.copy(name, &format!("original-{name}"));
        let saved = work.copy(name, name);
        assert_eq!(rotate_and_adjust(&saved, start, true), Ok(Saved::Pixels), "{name}");
        let (stored_before, _) = read(&original);
        let (stored_after, orientation) = read(&saved);
        assert_eq!(orientation, 1, "{name}");
        same(&stored_after, &adjusted(&expected(&stored_before, start, true)), name);
        let ids: Vec<String> = webp_parts(&fs::read(&saved).unwrap()).into_iter().map(|(id, _)| id).collect();
        assert!(ids.contains(&"VP8L".to_string()) && !ids.contains(&"VP8 ".to_string()), "{name}: {ids:?}");
        let Some(descriptions) = pillow(&[&original, &saved]) else { continue };
        let wanted = adjusted(&expected(&pillow_image(&descriptions[0], "stored0"), start, true));
        same(&pillow_image(&descriptions[1], "shown"), &wanted, &format!("Pillow: {name}"));
        for key in ["format", "icc", "xmp", "make", "datetime"] {
            assert_eq!(descriptions[1][key], descriptions[0][key], "Pillow: {key} of {name}");
        }
        assert!(matches!(descriptions[1]["orientation"].as_str(), "None" | "1"), "Pillow: orientation of {name}");
    }
}

/// The description avifdec prints of an AVIF file. None if avifdec is not installed.
fn avif_info(path: &Path) -> Option<String> {
    let output = Command::new("avifdec").arg("--info").arg(path).output().ok()?;
    assert!(output.status.success(), "avifdec cannot read {path:?}");
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[test]
fn avif_adjustments_encode_again() {
    let work = Work::new("avif-pixels");
    let turned = work.copy("lossless.avif", "turned.avif");
    assert_eq!(rotate(&turned, 1, true), Ok(Saved::OrientationTag));
    let mut files: Vec<(String, Vec<u8>, u16)> =
        [("lossless.avif", 1), ("lossless_alpha.avif", 1), ("lossless_exif_6.avif", 6), ("pillow_metadata.avif", 3), ("lossy_p3.avif", 1)]
            .iter()
            .map(|(name, start)| (name.to_string(), sample(name), *start))
            .collect();
    files.push(("tagged_6.avif".into(), fs::read(&turned).unwrap(), 6));
    for (name, bytes, start) in &files {
        let original = work.file(&format!("original-{name}"), bytes);
        let saved = work.file(name, bytes);
        assert_eq!(rotate_and_adjust(&saved, *start, true), Ok(Saved::Pixels), "{name}");
        let wanted = adjusted(&expected(&read(&original).0, *start, true));
        let difference = mean_difference(&read(&saved).0, &wanted);
        let wrong = mean_difference(&read(&saved).0, &wanted.rotate180());
        println!("{name}: mean difference {difference:.2}, to the picture turned by 180 degrees {wrong:.2}");
        assert!(difference < LOSSY_TOLERANCE, "{name}: mean difference {difference}");
        if let Some(shown) = avifdec(&saved) {
            let difference = mean_difference(&shown, &wanted);
            assert!(difference < LOSSY_TOLERANCE, "avifdec: {name}: mean difference {difference}");
        }
        if let Some(tag) = exiv2(&saved, "Exif.Image.Orientation") {
            assert!(matches!(tag.as_deref(), None | Some("1")), "{name}: orientation tag {tag:?} read by exiv2");
            assert_eq!(exiv2(&saved, "Exif.Image.Make"), exiv2(&original, "Exif.Image.Make"), "{name}: other tag");
            assert_eq!(exiv2(&saved, "Exif.Image.Orientation").is_some(), exiv2(&original, "Exif.Image.Orientation").is_some());
        }
        if let Some(info) = avif_info(&saved) {
            assert!(info.contains("Transformations: None"), "{name}: {info}");
            if name == "lossy_p3.avif" {
                assert!(info.contains("Color Primaries: 12") && info.contains("Transfer Char. : 13"), "{name}: {info}");
            }
        }
        let Some(descriptions) = pillow(&[&original, &saved]) else { continue };
        assert!(matches!(descriptions[1]["orientation"].as_str(), "None" | "1"), "Pillow: transforms of {name}");
        for key in ["format", "mode", "icc", "xmp", "make", "datetime"] {
            assert_eq!(descriptions[1][key], descriptions[0][key], "Pillow: {key} of {name}");
        }
    }
}

#[test]
fn what_cannot_be_written_stays_unchanged() {
    let work = Work::new("unsupported");
    let none = Adjust::default();
    let cases: Vec<(&str, Vec<u8>, Adjust, &str)> = vec![
        ("animated_lossless.webp", sample("animated_lossless.webp"), none, "Save not supported: rotation of animated lossless WebP"),
        ("animated_lossless.webp", sample("animated_lossless.webp"), TONE, "Save not supported: adjustments and effects on animated WebP"),
        ("animated_lossy.webp", sample("animated_lossy.webp"), TONE, "Save not supported: adjustments and effects on animated WebP"),
        ("animated.avif", sample("animated.avif"), TONE, "Save not supported: adjustments and effects on animated AVIF"),
        (
            "lossy_10_bit.avif",
            sample("lossy_10_bit.avif"),
            Adjust { invert: true, ..none },
            "Save not supported: effects on AVIF with more than 8 bits per channel",
        ),
        ("cmyk.jpg", sample("cmyk.jpg"), Adjust { brightness: 5, ..none }, "Save not supported: adjustments on CMYK JPEG"),
        ("cmyk.tif", sample("cmyk.tif"), none, "Save not supported: CMYK TIFF"),
        ("pages.tif", sample("pages.tif"), none, "Save not supported: multi-page TIFF"),
        ("many_colors.gif", sample("many_colors.gif"), none, "Save not supported: GIF frame with more than 256 colors"),
        ("animated.png", sample("animated.png"), none, "Save not supported: animated PNG"),
        ("notes.png", b"not an image".to_vec(), none, "Save not supported: file format"),
    ];
    for (name, bytes, adjust, message) in cases {
        let path = work.file(name, &bytes);
        let request = SaveRequest { path: &path, file_orient: Orient::NORMAL, view_orient: Orient::NORMAL.rotated_cw(), adjust };
        assert_eq!(save(&request), Err(message.to_string()), "{name}");
        assert!(fs::read(&path).unwrap() == bytes, "{name}: file changed");
        assert_eq!(work.names(), [name], "{name}: files in the folder");
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn unchanged_view_writes_nothing() {
    let missing = Path::new("/nonexistent/picture.png");
    for start in 1..=8 {
        let orient = Orient::from_exif(start);
        let request = SaveRequest { path: missing, file_orient: orient, view_orient: orient, adjust: Adjust::default() };
        assert_eq!(save(&request), Ok(Saved::Unchanged));
    }
}

#[test]
fn errors_leave_the_original_and_no_temporary_file() {
    let work = Work::new("errors");
    for name in ["quality_75.jpg", "rgb8.png"] {
        let bytes = sample(name);
        let path = work.copy(name, name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert_eq!(rotate(&path, 1, true), Err(format!("Save failed: {name}: Permission denied")), "read-only file");
        assert!(fs::read(&path).unwrap() == bytes);

        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&work.0, fs::Permissions::from_mode(0o555)).unwrap();
        let result = rotate(&path, 1, true);
        fs::set_permissions(&work.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(result, Err(format!("Save failed: {name}: Permission denied")), "read-only folder");
        assert!(fs::read(&path).unwrap() == bytes);
        assert_eq!(work.names(), [name]);
        fs::remove_file(path).unwrap();
    }
    let missing = work.0.join("missing.jpg");
    assert_eq!(rotate(&missing, 1, true), Err("Save failed: missing.jpg: No such file or directory".into()));
}

#[test]
fn failed_rename_removes_the_temporary_file() {
    let work = Work::new("rename");
    let folder = work.0.join("folder.jpg");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inside"), b"kept").unwrap();
    assert!(replace(&folder, b"new bytes").is_err(), "a file cannot take the place of a folder");
    assert_eq!(work.names(), ["folder.jpg"]);
    assert_eq!(fs::read(folder.join("inside")).unwrap(), b"kept");
}

#[test]
fn save_keeps_the_file_mode_and_follows_a_link() {
    let work = Work::new("mode");
    for name in ["quality_75.jpg", "rgb8.png"] {
        let path = work.copy(name, name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let link = work.0.join(format!("link-{name}"));
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(rotate(&link, 1, true).is_ok());
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o7777, 0o640, "{name}: mode");
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "{name}: the link stays a link");
        assert!(fs::read(&path).unwrap() != sample(name), "{name}: the file behind the link is written");
        assert_eq!(work.names().len(), 2, "{name}: no temporary file");
        fs::remove_file(link).unwrap();
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn pixels_turn_like_the_image_crate() {
    for (width, height) in [(5, 3), (1, 4), (6, 6)] {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, y| image::Rgba([x as u8, y as u8, 7, 9])));
        for value in 1..=8 {
            let turned = Pixels::of(image.clone()).oriented(Orient::from_exif(value));
            let wanted = oriented(&image, value);
            assert_eq!((turned.width, turned.height), wanted.dimensions(), "orientation {value}");
            assert_eq!(turned.data, wanted.as_bytes(), "orientation {value}");
        }
    }
}

#[test]
fn exif_block_gets_the_tag_without_moving_other_values() {
    for big in [false, true] {
        let mut tiff = exif_block(big, None);
        let before = tiff.clone();
        save_exif::set_orientation(&mut tiff, 7).unwrap();
        assert_eq!(save_exif::orientation(&tiff), Some(7));
        assert_eq!(tiff[..4], before[..4]);
        assert_eq!(tiff[8..before.len()], before[8..], "the old bytes stay where they were");
        let mut tagged = exif_block(big, Some(3));
        let length = tagged.len();
        save_exif::set_orientation(&mut tagged, 8).unwrap();
        assert_eq!((save_exif::orientation(&tagged), tagged.len()), (Some(8), length));
    }
    assert_eq!(save_exif::orientation(&save_exif::minimal(6)), Some(6));
}

/// A picture like a photo: soft shapes, fine texture and sensor noise.
fn photo(width: u32, height: u32) -> image::RgbImage {
    let mut random = fastrand::Rng::with_seed(7);
    image::RgbImage::from_fn(width, height, |x, y| {
        let (u, v) = (f64::from(x) / f64::from(width), f64::from(y) / f64::from(height));
        let shape = ((u * 9.0).sin() * (v * 7.0).cos() + 1.0) / 2.0;
        let texture = ((f64::from(x) * 0.9).sin() * (f64::from(y) * 1.3).sin()) * 0.06;
        let mut channel = |base: f64| {
            let noise = (random.f64() - 0.5) * 0.04;
            ((base + texture + noise).clamp(0.0, 1.0) * 255.0) as u8
        };
        image::Rgb([channel(shape), channel(u * 0.7 + shape * 0.3), channel(v * 0.8 + 0.1)])
    })
}

fn psnr(left: &DynamicImage, right: &DynamicImage) -> f64 {
    let (left, right) = (left.to_rgb8(), right.to_rgb8());
    let sum: f64 = left.iter().zip(right.iter()).map(|(a, b)| f64::from(a.abs_diff(*b)).powi(2)).sum();
    10.0 * (255.0 * 255.0 / (sum / left.len() as f64)).log10()
}

/// Prints time, file size and PSNR of the AVIF encoder for a 12 megapixel picture; run with --ignored --nocapture.
#[test]
#[ignore]
fn measure_avif_settings() {
    let picture = DynamicImage::ImageRgb8(photo(4000, 3000));
    for (speed, quality) in [(10, 80), (8, 80), (6, 80), (4, 80), (6, 60), (6, 90), (8, 60), (8, 90)] {
        let mut encoded = Vec::new();
        let started = std::time::Instant::now();
        AvifEncoder::new_with_speed_quality(&mut encoded, speed, quality)
            .write_image(picture.as_bytes(), picture.width(), picture.height(), picture.color().into())
            .unwrap();
        let seconds = started.elapsed().as_secs_f64();
        let decoded = image::load_from_memory_with_format(&encoded, image::ImageFormat::Avif).unwrap();
        println!(
            "speed {speed:2} quality {quality}: {seconds:6.2} s, {:8} bytes, PSNR {:.2} dB",
            encoded.len(),
            psnr(&picture, &decoded)
        );
    }
}

#[test]
fn float_tiff_keeps_its_samples() {
    let work = Work::new("float");
    let buffer = image::Rgb32FImage::from_fn(7, 5, |x, y| image::Rgb([x as f32 / 6.0, y as f32 / 4.0, (x + y) as f32 / 10.0]));
    let picture = DynamicImage::ImageRgb32F(buffer);
    let mut encoded = std::io::Cursor::new(Vec::new());
    picture.write_with_encoder(TiffEncoder::new(&mut encoded)).unwrap();
    let path = work.file("float.tif", encoded.get_ref());
    assert_eq!(rotate(&path, 1, true), Ok(Saved::Pixels));
    same(&read(&path).0, &picture.rotate90(), "float.tif");
    assert_eq!(rotate_and_adjust(&path, 1, false), Ok(Saved::Pixels));
    let wanted: Vec<f32> = picture.as_flat_samples_f32().unwrap().samples.iter().map(|value| TONE.map(f64::from(*value)) as f32).collect();
    assert_eq!(read(&path).0.as_flat_samples_f32().unwrap().samples, wanted);
}

#[test]
fn tiff_folder_that_points_at_itself_ends() {
    let work = Work::new("loop");
    let mut bytes = sample("exif_folders.tif");
    let value_of = |bytes: &[u8], entry: [u8; 8]| bytes.windows(8).position(|window| window == entry).unwrap() + 8;
    let photo = value_of(&bytes, [0x87, 0x69, 0, 4, 0, 0, 0, 1]);
    let interoperability = value_of(&bytes, [0xA0, 0x05, 0, 4, 0, 0, 0, 1]);
    bytes.copy_within(photo..photo + 4, interoperability);
    let path = work.file("loop.tif", &bytes);
    assert_eq!(rotate(&path, 7, true), Ok(Saved::Pixels));
    assert_eq!(read(&path).1, 1);
    if let Some(date) = exiv2(&path, "Exif.Photo.DateTimeOriginal") {
        assert_eq!(date.as_deref(), Some("2026:01:02 03:04:05"));
    }
}
