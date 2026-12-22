use std::cmp::Ordering;
use std::iter::Peekable;
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, ColorType, DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};

use crate::avif;
use crate::avif_boxes;
use crate::svg;
use crate::frame::Frame;
use crate::orient::Orient;

pub const EXTENSIONS: [&str; 12] =
    ["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "avif", "ico", "svg", "svgz"];

const SVG_EXTENSIONS: [&str; 2] = ["svg", "svgz"];

pub const VIDEO_EXTENSIONS: [&str; 12] =
    ["mp4", "m4v", "mkv", "webm", "mov", "avi", "mpg", "mpeg", "ts", "ogv", "wmv", "flv"];

const FORMATS: [ImageFormat; 8] = [
    ImageFormat::Jpeg,
    ImageFormat::Png,
    ImageFormat::Gif,
    ImageFormat::WebP,
    ImageFormat::Bmp,
    ImageFormat::Tiff,
    ImageFormat::Avif,
    ImageFormat::Ico,
];

pub const NOT_SUPPORTED: &str = "File format is not supported";
pub const TOO_LARGE: &str = "Image is too large";

fn extension_in(path: &Path, known: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| known.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

pub fn has_supported_extension(path: &Path) -> bool {
    extension_in(path, &EXTENSIONS) || is_video(path)
}

/// refid: 337
pub fn is_video(path: &Path) -> bool {
    if extension_in(path, &["ts"]) {
        return starts_as_transport_stream(path);
    }
    extension_in(path, &VIDEO_EXTENSIONS)
}

fn starts_as_transport_stream(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 189];
    File::open(path).and_then(|mut file| file.read_exact(&mut head)).is_ok() && head[0] == 0x47 && head[188] == 0x47
}

#[derive(Clone, Copy)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
}

impl Probe {
    pub fn decoded_bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * 4
    }
}

/// refid: 60
trait Reason {
    fn reason(self) -> String;
}

impl Reason for std::io::Error {
    fn reason(self) -> String {
        avif_boxes::read_error(self)
    }
}

impl Reason for ImageError {
    fn reason(self) -> String {
        match self {
            ImageError::IoError(error) => error.reason(),
            ImageError::Unsupported(_) => NOT_SUPPORTED.into(),
            ImageError::Limits(_) => TOO_LARGE.into(),
            _ => avif_boxes::DAMAGED.into(),
        }
    }
}

impl Reason for std::num::TryFromIntError {
    fn reason(self) -> String {
        TOO_LARGE.into()
    }
}

fn text(error: impl Reason) -> String {
    error.reason()
}

fn open(path: &Path) -> Result<ImageReader<BufReader<File>>, String> {
    supported(ImageReader::open(path).map_err(text)?.with_guessed_format().map_err(text)?)
}

/// Reads the whole file at once and returns a reader of its bytes with the format of their start,
/// or of the extension if the start names none, as ImageReader::open guesses it. Some file systems
/// and on-access virus scanners make each read cost milliseconds, and the PNG decoder reads 8 KB
/// at a time: with clamonacc watching the folder, 400 reads of a 3.3 MB PNG took 1.4 s.
fn read_whole(path: &Path) -> Result<ImageReader<Cursor<Vec<u8>>>, String> {
    let mut reader = ImageReader::new(Cursor::new(std::fs::read(path).map_err(text)?));
    if let Ok(format) = ImageFormat::from_path(path) {
        reader.set_format(format);
    }
    supported(reader.with_guessed_format().map_err(text)?)
}

fn supported<R: std::io::BufRead + std::io::Seek>(reader: ImageReader<R>) -> Result<ImageReader<R>, String> {
    match reader.format() {
        Some(format) if FORMATS.contains(&format) => Ok(reader),
        _ => Err(NOT_SUPPORTED.into()),
    }
}

/// refid: 61
pub fn probe(path: &Path) -> Result<Probe, String> {
    if extension_in(path, &SVG_EXTENSIONS) {
        let (width, height) = svg::probe(&std::fs::read(path).map_err(text)?, path)?;
        return Ok(Probe { width, height });
    }
    let reader = open(path)?;
    let format = reader.format().ok_or(NOT_SUPPORTED)?;
    let (width, height) = if format == ImageFormat::Avif {
        let info = avif::probe(path)?;
        (info.width, info.height)
    } else {
        reader.into_dimensions().map_err(text)?
    };
    Ok(Probe { width, height })
}

fn orient_of(decoder: &mut impl ImageDecoder) -> Orient {
    decoder
        .orientation()
        .map(|orientation| Orient::from_exif(u16::from(orientation.to_exif())))
        .unwrap_or_default()
}

/// refid: 62
fn compact(mut frame: Frame) -> Frame {
    if frame.channels != 4 || frame.data.chunks_exact(4).any(|pixel| pixel[3] != 255) {
        return frame;
    }
    let pixels = frame.data.len() / 4;
    let data = frame.data.as_mut_slice();
    // Two pixels at a time move from byte 8p to byte 6p, as one word whose last two bytes the next
    // pair overwrites. The word ends at 6p + 8, before the next pair to read at 8p + 8.
    for pair in 0..pixels / 2 {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&data[pair * 8..][..8]);
        let word = u64::from_le_bytes(bytes);
        let packed = (word & 0x00FF_FFFF) | ((word >> 8) & 0xFFFF_FF00_0000);
        data[pair * 6..][..8].copy_from_slice(&packed.to_le_bytes());
    }
    if pixels % 2 == 1 {
        let last = pixels - 1;
        data.copy_within(last * 4..last * 4 + 3, last * 3);
    }
    frame.data.truncate(pixels * 3);
    frame.data.shrink_to_fit();
    frame.channels = 3;
    frame
}

fn read_still(decoder: impl ImageDecoder) -> Result<Frame, String> {
    let (width, height) = decoder.dimensions();
    let frame = match decoder.color_type() {
        color @ (ColorType::Rgb8 | ColorType::Rgba8) => {
            let size = usize::try_from(decoder.total_bytes()).map_err(text)?;
            let mut data = vec![0u8; size];
            decoder.read_image(&mut data).map_err(text)?;
            let channels = if color == ColorType::Rgb8 { 3 } else { 4 };
            Frame { width, height, channels, data, delay_ms: 0 }
        }
        _ => {
            let image = DynamicImage::from_decoder(decoder).map_err(text)?;
            if image.color().has_alpha() {
                Frame { width, height, channels: 4, data: image.into_rgba8().into_raw(), delay_ms: 0 }
            } else {
                Frame { width, height, channels: 3, data: image.into_rgb8().into_raw(), delay_ms: 0 }
            }
        }
    };
    Ok(compact(frame))
}

/// refid: 63
fn frame_delay(delay: image::Delay) -> u32 {
    let (numerator, denominator) = delay.numer_denom_ms();
    let milliseconds = numerator.checked_div(denominator).unwrap_or(0);
    if milliseconds <= 10 { 100 } else { milliseconds }
}

fn read_frames<'a>(
    decoder: impl AnimationDecoder<'a>,
    orient: Orient,
    sink: &mut dyn FnMut(Orient, Frame) -> bool,
) -> Result<(), String> {
    for frame in decoder.into_frames() {
        let frame = frame.map_err(text)?;
        let delay_ms = frame_delay(frame.delay());
        let buffer = frame.into_buffer();
        let (width, height) = buffer.dimensions();
        let frame = compact(Frame { width, height, channels: 4, data: buffer.into_raw(), delay_ms });
        if !sink(orient, frame) {
            break;
        }
    }
    Ok(())
}

/// refid: 64
pub fn decode(path: &Path, sink: &mut dyn FnMut(Orient, Frame) -> bool) -> Result<(), String> {
    if extension_in(path, &SVG_EXTENSIONS) {
        sink(Orient::NORMAL, compact(svg::decode(&std::fs::read(path).map_err(text)?, path)?));
        return Ok(());
    }
    let reader = read_whole(path)?;
    match reader.format() {
        Some(ImageFormat::Gif) => {
            let decoder = GifDecoder::new(reader.into_inner()).map_err(text)?;
            read_frames(decoder, Orient::NORMAL, sink)
        }
        Some(ImageFormat::WebP) => {
            let mut decoder = WebPDecoder::new(reader.into_inner()).map_err(text)?;
            let orient = orient_of(&mut decoder);
            if decoder.has_animation() {
                read_frames(decoder, orient, sink)
            } else {
                sink(orient, read_still(decoder)?);
                Ok(())
            }
        }
        Some(ImageFormat::Avif) => {
            let info = avif::probe(path)?;
            if info.animated {
                avif::decode_sequence(path, &mut |frame| sink(info.orient, frame))
            } else {
                sink(info.orient, compact(avif::decode_still(reader.into_inner().get_ref(), info.width, info.height)?));
                Ok(())
            }
        }
        _ => {
            let mut decoder = reader.into_decoder().map_err(text)?;
            let orient = orient_of(&mut decoder);
            sink(orient, read_still(decoder)?);
            Ok(())
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    Name,
    DateModified,
    Size,
    Type,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [SortBy::Name, SortBy::DateModified, SortBy::Size, SortBy::Type];

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::DateModified => "Date Modified",
            SortBy::Size => "Size",
            SortBy::Type => "Type",
        }
    }
}

pub struct Entry {
    pub path: PathBuf,
    name: String,
    extension: String,
    modified: SystemTime,
    size: u64,
}

/// refid: 65
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    // Most names are ASCII, where a byte is a character and lowercase is to_ascii_lowercase.
    let order = if left.is_ascii() && right.is_ascii() {
        fn lower(byte: u8) -> char {
            char::from(byte.to_ascii_lowercase())
        }
        lowercase_cmp(left.bytes().map(lower).peekable(), right.bytes().map(lower).peekable())
    } else {
        lowercase_cmp(left.chars().flat_map(char::to_lowercase).peekable(), right.chars().flat_map(char::to_lowercase).peekable())
    };
    order.then_with(|| left.cmp(right))
}

/// Compares two names given as their lowercase characters: digit runs by their number, everything
/// else character by character, and a name that is a beginning of the other comes first.
fn lowercase_cmp<I: Iterator<Item = char>>(mut a: Peekable<I>, mut b: Peekable<I>) -> Ordering {
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let order = number_cmp(&mut a, &mut b);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
            (rest_a, rest_b) => return rest_a.is_some().cmp(&rest_b.is_some()),
        }
    }
}

/// Takes the digit runs off the front of `a` and `b` and compares them as numbers: leading zeros
/// do not count, a longer number is larger, and numbers of one length compare digit by digit.
fn number_cmp<I: Iterator<Item = char>>(a: &mut Peekable<I>, b: &mut Peekable<I>) -> Ordering {
    while a.next_if_eq(&'0').is_some() {}
    while b.next_if_eq(&'0').is_some() {}
    let mut first_difference = Ordering::Equal;
    loop {
        match (a.next_if(char::is_ascii_digit), b.next_if(char::is_ascii_digit)) {
            (Some(x), Some(y)) => first_difference = first_difference.then(x.cmp(&y)),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return first_difference,
        }
    }
}

pub fn list_folder(folder: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !has_supported_extension(&path) {
                return None;
            }
            let metadata = std::fs::metadata(&path).ok()?;
            if !metadata.is_file() {
                return None;
            }
            Some(Entry {
                name: path.file_name()?.to_string_lossy().into_owned(),
                extension: path.extension()?.to_string_lossy().to_lowercase(),
                modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                size: metadata.len(),
                path,
            })
        })
        .collect()
}

pub fn sort_entries(entries: &mut [Entry], sort_by: SortBy) {
    entries.sort_by(|a, b| {
        let by_name = || natural_cmp(&a.name, &b.name);
        match sort_by {
            SortBy::Name => by_name(),
            SortBy::DateModified => a.modified.cmp(&b.modified).then_with(by_name),
            SortBy::Size => a.size.cmp(&b.size).then_with(by_name),
            SortBy::Type => a.extension.cmp(&b.extension).then_with(by_name),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut names = vec!["img10.png", "IMG2.png", "img1.png", "a.png", "img02.png", "B.png"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["a.png", "B.png", "img1.png", "IMG2.png", "img02.png", "img10.png"]);
    }

    fn digits_end(text: &[char], start: usize) -> usize {
        let mut end = start;
        while end < text.len() && text[end].is_ascii_digit() {
            end += 1;
        }
        end
    }

    /// The first form of natural_cmp, with the characters and numbers collected into vectors, to
    /// check the one without allocations against.
    fn natural_cmp_plain(left: &str, right: &str) -> Ordering {
        let a: Vec<char> = left.chars().flat_map(char::to_lowercase).collect();
        let b: Vec<char> = right.chars().flat_map(char::to_lowercase).collect();
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
                let (end_a, end_b) = (digits_end(&a, i), digits_end(&b, j));
                let number_a: Vec<char> = a[i..end_a].iter().copied().skip_while(|c| *c == '0').collect();
                let number_b: Vec<char> = b[j..end_b].iter().copied().skip_while(|c| *c == '0').collect();
                let order = number_a.len().cmp(&number_b.len()).then_with(|| number_a.cmp(&number_b));
                if order != Ordering::Equal {
                    return order;
                }
                (i, j) = (end_a, end_b);
            } else {
                if a[i] != b[j] {
                    return a[i].cmp(&b[j]);
                }
                i += 1;
                j += 1;
            }
        }
        (a.len() - i).cmp(&(b.len() - j)).then_with(|| left.cmp(right))
    }

    #[test]
    fn natural_order_matches_the_plain_form() {
        const LETTERS: [char; 16] = ['0', '0', '1', '2', '9', 'a', 'A', 'b', 'Z', ' ', '.', '\u{130}', '\u{df}', '\u{e9}', '\u{c9}', '\u{1e9e}'];
        let mut random = fastrand::Rng::with_seed(11);
        let name = |random: &mut fastrand::Rng| -> String { (0..random.usize(..9)).map(|_| LETTERS[random.usize(..LETTERS.len())]).collect() };
        for _ in 0..200_000 {
            let (left, right) = (name(&mut random), name(&mut random));
            assert_eq!(natural_cmp(&left, &right), natural_cmp_plain(&left, &right), "{left:?} against {right:?}");
        }
        let names = camera_names(2000);
        for pair in names.windows(2) {
            assert_eq!(natural_cmp(&pair[0], &pair[1]), natural_cmp_plain(&pair[0], &pair[1]), "{:?} against {:?}", pair[0], pair[1]);
        }
    }

    fn camera_names(count: usize) -> Vec<String> {
        let mut random = fastrand::Rng::with_seed(7);
        let mut names: Vec<String> = (0..count)
            .map(|index| match index % 4 {
                0 => format!("IMG_2024{:02}{:02}_{:06}.jpg", random.u32(1..13), random.u32(1..29), random.u32(..240000)),
                1 => format!("DSC{:05}.JPG", random.u32(..100000)),
                2 => format!("PXL_2025{:04}_{:09}.MP.jpg", random.u32(101..1232), random.u32(..1000000000)),
                _ => format!("Urlaub {} ({}).jpeg", random.u32(1..2000), random.u32(1..10)),
            })
            .collect();
        random.shuffle(&mut names);
        names
    }

    /// Prints how long sorting 20 000 camera file names by name takes, with natural_cmp and with its
    /// plain form in turn: the medians and minima of 11 runs after 2 runs to warm up, and the mean
    /// of the paired differences with its standard error. Run it with
    /// `cargo test --release measure_sort -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures the speed of sorting by name; run in release with --nocapture"]
    fn measure_sort() {
        const WARM_UP: usize = 2;
        const RUNS: usize = 11;
        let names = camera_names(20_000);
        let entries = || -> Vec<Entry> {
            names
                .iter()
                .map(|name| Entry {
                    path: PathBuf::from(name),
                    name: name.clone(),
                    extension: name.rsplit('.').next().unwrap_or_default().to_lowercase(),
                    modified: SystemTime::UNIX_EPOCH,
                    size: 0,
                })
                .collect()
        };
        let (mut fast, mut plain) = (Vec::with_capacity(RUNS), Vec::with_capacity(RUNS));
        for run in 0..WARM_UP + RUNS {
            let mut list = entries();
            let started = std::time::Instant::now();
            sort_entries(std::hint::black_box(&mut list), SortBy::Name);
            let fast_ms = started.elapsed().as_secs_f64() * 1e3;
            let mut list_plain = entries();
            let started = std::time::Instant::now();
            std::hint::black_box(&mut list_plain).sort_by(|a, b| natural_cmp_plain(&a.name, &b.name));
            let plain_ms = started.elapsed().as_secs_f64() * 1e3;
            assert!(list.iter().zip(&list_plain).all(|(a, b)| a.name == b.name));
            if run >= WARM_UP {
                fast.push(fast_ms);
                plain.push(plain_ms);
            }
        }
        let differences: Vec<f64> = plain.iter().zip(&fast).map(|(plain, fast)| plain - fast).collect();
        let mean = differences.iter().sum::<f64>() / RUNS as f64;
        let spread = (differences.iter().map(|difference| (difference - mean).powi(2)).sum::<f64>() / (RUNS - 1) as f64).sqrt();
        fast.sort_by(f64::total_cmp);
        plain.sort_by(f64::total_cmp);
        println!(
            "sort 20000 names: median {:.3} ms (min {:.3}), plain form {:.3} ms (min {:.3}), plain - fast {mean:.3} ± {:.3} ms, {RUNS} pairs",
            fast[RUNS / 2],
            fast[0],
            plain[RUNS / 2],
            plain[0],
            spread / (RUNS as f64).sqrt()
        );
    }

    #[test]
    fn natural_order_is_total() {
        let names = ["a1", "a01", "A1", "a", "a1b", "a10", "a9", "", "1", "01"];
        for x in names {
            for y in names {
                assert_eq!(natural_cmp(x, y), natural_cmp(y, x).reverse());
                assert_eq!(natural_cmp(x, y) == Ordering::Equal, x == y);
            }
        }
    }

    #[test]
    fn only_a_transport_stream_is_a_ts_video() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/pixelview-ts-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("app.ts");
        std::fs::write(&script, "export const answer: number = 42;\n".repeat(20)).unwrap();
        let mut packets = vec![0u8; 188 * 3];
        for packet in packets.chunks_mut(188) {
            packet[0] = 0x47;
        }
        let stream = folder.join("film.TS");
        std::fs::write(&stream, &packets).unwrap();
        let short = folder.join("short.ts");
        std::fs::write(&short, [0x47]).unwrap();
        assert!(is_video(&stream));
        assert!(!is_video(&script));
        assert!(!is_video(&short));
        assert!(!is_video(&folder.join("missing.ts")));
        let mut listed: Vec<String> = list_folder(&folder).into_iter().map(|entry| entry.name).collect();
        listed.sort();
        assert_eq!(listed, ["film.TS"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn extensions() {
        assert!(has_supported_extension(Path::new("a/b.JPG")));
        assert!(has_supported_extension(Path::new("b.tiff")));
        assert!(!has_supported_extension(Path::new("b.xyz")));
        assert!(!has_supported_extension(Path::new("jpg")));
        assert!(has_supported_extension(Path::new("a/film.MKV")));
        assert!(is_video(Path::new("a/film.webm")));
        assert!(!is_video(Path::new("a/b.png")));
        assert!(!is_video(Path::new("mp4")));
    }

    #[test]
    fn opaque_alpha_is_dropped() {
        let frame = Frame { width: 2, height: 1, channels: 4, data: vec![1, 2, 3, 255, 4, 5, 6, 255], delay_ms: 0 };
        let frame = compact(frame);
        assert_eq!((frame.channels, frame.data), (3, vec![1, 2, 3, 4, 5, 6]));
        let frame = Frame { width: 2, height: 1, channels: 4, data: vec![1, 2, 3, 255, 4, 5, 6, 0], delay_ms: 0 };
        assert_eq!(compact(frame).channels, 4);
    }

    /// The plain form of compact, one pixel at a time, to check the fast one against.
    fn compact_plain(mut frame: Frame) -> Frame {
        if frame.channels != 4 || frame.data.chunks_exact(4).any(|pixel| pixel[3] != 255) {
            return frame;
        }
        frame.data = frame.data.chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
        frame.channels = 3;
        frame
    }

    fn random_frame(width: u32, height: u32, random: &mut fastrand::Rng) -> Frame {
        let mut data: Vec<u8> = (0..width as usize * height as usize * 4).map(|_| random.u8(..)).collect();
        for pixel in data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Frame { width, height, channels: 4, data, delay_ms: 0 }
    }

    #[test]
    fn compact_matches_the_plain_form() {
        let mut random = fastrand::Rng::with_seed(3);
        for (width, height) in [(0, 0), (1, 1), (2, 1), (3, 1), (5, 1), (7, 3), (64, 33), (1031, 3)] {
            let frame = random_frame(width, height, &mut random);
            let copy = Frame { data: frame.data.clone(), ..frame };
            let (fast, plain) = (compact(frame), compact_plain(copy));
            assert_eq!(fast.channels, plain.channels, "{width} x {height}");
            assert!(fast.data == plain.data, "{width} x {height}");
        }
        let mut frame = random_frame(1031, 3, &mut random);
        let last = frame.data.len() - 1;
        frame.data[last] = 254;
        assert_eq!(compact(frame).channels, 4);
    }

    /// Prints how long compact and its plain form take for opaque photos: the median and the
    /// minimum of 11 runs of each after 2 runs to warm up, the runs of the two taking turns, and
    /// the mean of the paired differences with its standard error. Run it with
    /// `cargo test --release measure_compact -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures the speed of compact; run in release with --nocapture"]
    fn measure_compact() {
        const WARM_UP: usize = 2;
        const RUNS: usize = 11;
        println!("{:12} {:>12} {:>9} {:>12} {:>9} {:>20}  runs", "size", "fast median", "fast min", "plain median", "plain min", "plain - fast ms");
        for (width, height) in [(4000u32, 3000u32), (8160, 6120)] {
            let photo = random_frame(width, height, &mut fastrand::Rng::with_seed(7));
            let time = |run: fn(Frame) -> Frame| {
                let frame = Frame { data: photo.data.clone(), ..photo };
                let started = std::time::Instant::now();
                let frame = std::hint::black_box(run(std::hint::black_box(frame)));
                let elapsed = started.elapsed().as_secs_f64() * 1e3;
                assert_eq!(frame.channels, 3);
                elapsed
            };
            let (mut fast, mut plain) = (Vec::with_capacity(RUNS), Vec::with_capacity(RUNS));
            for run in 0..WARM_UP + RUNS {
                let pair = (time(compact), time(compact_plain));
                if run >= WARM_UP {
                    fast.push(pair.0);
                    plain.push(pair.1);
                }
            }
            let differences: Vec<f64> = plain.iter().zip(&fast).map(|(plain, fast)| plain - fast).collect();
            let mean = differences.iter().sum::<f64>() / RUNS as f64;
            let spread = (differences.iter().map(|difference| (difference - mean).powi(2)).sum::<f64>() / (RUNS - 1) as f64).sqrt();
            fast.sort_by(f64::total_cmp);
            plain.sort_by(f64::total_cmp);
            println!(
                "{:12} {:12.3} {:9.3} {:12.3} {:9.3} {mean:12.3} ± {:5.3}  {RUNS}",
                format!("{width} x {height}"),
                fast[RUNS / 2],
                fast[0],
                plain[RUNS / 2],
                plain[0],
                spread / (RUNS as f64).sqrt()
            );
        }
    }
}
