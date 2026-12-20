use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use dav1d::pixel::{MatrixCoefficients, YUVRange};
use dav1d::{PixelLayout, PlanarImageComponent};
use mp4parse::{CodecType, Feature, ParseStrictness, SampleEntry, Track, TrackType};

use crate::avif_boxes::{self, DAMAGED, INCOMPLETE, read_error};
use crate::avif_yuv::{self, Layout, Matrix};
use crate::frame::Frame;
use crate::orient::Orient;

#[derive(Debug, PartialEq, Eq)]
pub struct AvifInfo {
    pub width: u32,
    pub height: u32,
    pub animated: bool,
    pub orient: Orient,
}

const NO_SIZE: &str = "Image size is missing in the file header";
const NO_SEQUENCE: &str = "Not an animated AVIF file";

/// refid: 13
fn container_orient(turns: Option<u8>, mirror: Option<u8>) -> Orient {
    let mut orient = Orient::NORMAL;
    for _ in 0..turns.unwrap_or(0) {
        orient = orient.rotated_ccw();
    }
    match mirror {
        Some(0) => orient.flip_y = !orient.flip_y,
        Some(_) => orient.flip_x = !orient.flip_x,
        None => {}
    }
    orient
}

/// refid: 14
fn orientation(tag: Option<u16>, turns: Option<u8>, mirror: Option<u8>) -> Orient {
    match (tag, turns.is_some() || mirror.is_some()) {
        (Some(tag), false) => Orient::from_exif(tag),
        _ => container_orient(turns, mirror),
    }
}

fn probe_from<R: Read + Seek>(file: &mut R, len: u64) -> Result<AvifInfo, String> {
    let scan = avif_boxes::scan(file, len)?;
    let item = match &scan.meta {
        Some(meta) => avif_boxes::read_meta(meta)?,
        None => avif_boxes::Item::default(),
    };
    let sequence = match &scan.moov {
        Some(moov) if scan.animation_brand => avif_boxes::read_moov(moov, scan.moov_header)?,
        _ => None,
    };
    if item.data_end > len {
        return Err(INCOMPLETE.into());
    }
    let tag = match (&scan.meta, item.exif) {
        (Some(meta), Some(place)) => avif_boxes::exif_orientation(file, len, meta, place)?,
        _ => None,
    };
    let animated = sequence.as_ref().is_some_and(|sequence| sequence.frames > 1);
    let (size, turns, mirror) = match &sequence {
        Some(sequence) if animated => {
            let transformed = sequence.turns.is_some() || sequence.mirror.is_some();
            let (turns, mirror) = if transformed { (sequence.turns, sequence.mirror) } else { (item.turns, item.mirror) };
            (Some((sequence.width, sequence.height)), turns, mirror)
        }
        _ => {
            let size = item.size.or(sequence.as_ref().map(|sequence| (sequence.width, sequence.height)));
            (size, item.turns, item.mirror)
        }
    };
    let (width, height) = size.ok_or(NO_SIZE)?;
    if width == 0 || height == 0 {
        return Err(DAMAGED.into());
    }
    let orient = orientation(tag, turns, mirror);
    Ok(AvifInfo { width, height, animated, orient })
}

pub fn probe(path: &Path) -> Result<AvifInfo, String> {
    let mut file = File::open(path).map_err(read_error)?;
    let len = file.metadata().map_err(read_error)?.len();
    probe_from(&mut file, len)
}

struct Samples {
    /// refid: 15
    places: Vec<(u64, usize)>,
    width: u32,
    height: u32,
}

fn is_av1(track: &Track) -> Option<(u32, u32)> {
    match track.stsd.as_ref()?.descriptions.first()? {
        SampleEntry::Video(entry) if entry.codec_type == CodecType::AV1 => {
            Some((u32::from(entry.width), u32::from(entry.height)))
        }
        _ => None,
    }
}

/// refid: 16
fn samples(track: &Track, len: u64) -> Result<Samples, String> {
    let (width, height) = is_av1(track).ok_or(DAMAGED)?;
    let (Some(stsc), Some(stco), Some(stsz)) = (&track.stsc, &track.stco, &track.stsz) else {
        return Err(DAMAGED.into());
    };
    let mut sizes = stsz.sample_sizes.iter();
    let mut runs = stsc.samples.iter().peekable();
    let mut per_chunk = 0;
    let mut places = Vec::new();
    for (chunk, offset) in stco.offsets.iter().enumerate() {
        while let Some(run) = runs.next_if(|run| run.first_chunk as usize <= chunk + 1) {
            per_chunk = run.samples_per_chunk;
        }
        let mut start = *offset;
        for _ in 0..per_chunk {
            let size = if stsz.sample_size != 0 { stsz.sample_size } else { *sizes.next().ok_or(DAMAGED)? };
            let end = start.checked_add(u64::from(size)).ok_or(DAMAGED)?;
            if size == 0 || places.len() as u64 >= len {
                return Err(DAMAGED.into());
            }
            if end > len {
                return Err(INCOMPLETE.into());
            }
            places.push((start, size as usize));
            start = end;
        }
    }
    if sizes.next().is_some() {
        return Err(DAMAGED.into());
    }
    Ok(Samples { places, width, height })
}

/// refid: 17
fn delays(timescale: u64, runs: impl Iterator<Item = (u32, u32)>, frames: usize) -> Result<Vec<u32>, String> {
    let timescale = u128::from(timescale);
    if timescale == 0 {
        return Err(DAMAGED.into());
    }
    let to_ms = |ticks: u128| (ticks * 1000 + timescale / 2) / timescale;
    let mut delays = Vec::new();
    let mut ticks = 0u128;
    'runs: for (count, duration) in runs {
        for _ in 0..count {
            if delays.len() == frames {
                break 'runs;
            }
            let start = to_ms(ticks);
            ticks += u128::from(duration);
            delays.push(u32::try_from(to_ms(ticks) - start).unwrap_or(u32::MAX).max(1));
        }
    }
    if delays.len() != frames {
        return Err(DAMAGED.into());
    }
    Ok(delays)
}

fn decoder(width: u32, height: u32) -> Result<dav1d::Decoder, String> {
    let mut settings = dav1d::Settings::new();
    settings.set_max_frame_delay(1);
    settings.set_all_layers(false);
    settings.set_frame_size_limit(width.saturating_mul(height));
    dav1d::Decoder::with_settings(&settings).map_err(|error| format!("AV1 decoder cannot start ({error})"))
}

fn decode<R: Read + Seek>(
    decoder: &mut dav1d::Decoder,
    file: &mut R,
    samples: &Samples,
    index: usize,
) -> Result<dav1d::Picture, String> {
    let failed = || format!("Frame {} cannot be decoded", index + 1);
    let (offset, size) = samples.places[index];
    let mut data = vec![0u8; size];
    file.seek(SeekFrom::Start(offset)).map_err(read_error)?;
    file.read_exact(&mut data).map_err(read_error)?;
    let picture = decode_data(decoder, data).ok_or_else(failed)?;
    if (picture.width(), picture.height()) != (samples.width, samples.height) {
        return Err(format!("Frame {} differs in size from the file header", index + 1));
    }
    Ok(picture)
}

/// Sends the coded data of one frame to `decoder` and returns the first picture it gives back.
fn decode_data(decoder: &mut dav1d::Decoder, data: Vec<u8>) -> Option<dav1d::Picture> {
    let mut pending = match decoder.send_data(data, None, None, None) {
        Ok(()) => false,
        Err(error) if error.is_again() => true,
        Err(_) => return None,
    };
    let mut picture = None;
    loop {
        let got = match decoder.get_picture() {
            Ok(next) => {
                picture = picture.or(Some(next));
                true
            }
            Err(error) if error.is_again() => false,
            Err(_) => return None,
        };
        if pending {
            pending = match decoder.send_pending_data() {
                Ok(()) => false,
                Err(error) if error.is_again() && got => true,
                Err(_) => return None,
            };
        } else if picture.is_some() || !got {
            break;
        }
    }
    picture
}

fn matrix(picture: &dav1d::Picture) -> Result<Matrix, String> {
    match picture.matrix_coefficients() {
        MatrixCoefficients::Identity => Ok(Matrix::Identity),
        MatrixCoefficients::BT709 => Ok(Matrix::BT709),
        MatrixCoefficients::Unspecified | MatrixCoefficients::BT470BG | MatrixCoefficients::ST170M => Ok(Matrix::BT601),
        MatrixCoefficients::BT470M => Ok(Matrix::FCC),
        MatrixCoefficients::ST240M => Ok(Matrix::SMPTE240),
        MatrixCoefficients::YCgCo => Ok(Matrix::YCgCo),
        MatrixCoefficients::BT2020NonConstantLuminance => Ok(Matrix::BT2020),
        other => Err(format!("Matrix coefficients are not supported ({})", other as u8)),
    }
}

struct Planes {
    picture: dav1d::Picture,
    planes: [dav1d::Plane; 3],
    matrix: Matrix,
}

impl Planes {
    fn new(picture: dav1d::Picture) -> Result<Planes, String> {
        let planes = [PlanarImageComponent::Y, PlanarImageComponent::U, PlanarImageComponent::V]
            .map(|component| picture.plane(component));
        let matrix = matrix(&picture)?;
        Ok(Planes { picture, planes, matrix })
    }

    fn view(&self) -> Result<avif_yuv::Picture<'_>, String> {
        let picture = &self.picture;
        let depth = picture.bits_per_component().map_or(0, |bits| bits.0) as u8;
        let strides = [PlanarImageComponent::Y, PlanarImageComponent::U, PlanarImageComponent::V]
            .map(|component| picture.stride(component) as usize);
        Ok(avif_yuv::Picture {
            width: picture.width() as usize,
            height: picture.height() as usize,
            depth,
            full_range: picture.color_range() == YUVRange::Full,
            layout: match picture.pixel_layout() {
                PixelLayout::I400 => Layout::I400,
                PixelLayout::I420 => Layout::I420,
                PixelLayout::I422 => Layout::I422,
                PixelLayout::I444 => Layout::I444,
            },
            matrix: self.matrix,
            planes: [0, 1, 2].map(|index| avif_yuv::Plane { data: self.planes[index].as_ref(), stride: strides[index] }),
        })
    }
}

/// Decodes the primary image of a still AVIF file and its alpha image, if it has one, to a frame
/// of `width` x `height` pixels, the size its header gives.
pub fn decode_still(path: &Path, width: u32, height: u32) -> Result<Frame, String> {
    let mut file = BufReader::new(File::open(path).map_err(read_error)?);
    decode_still_from(&mut file, width, height)
}

fn decode_still_from<R: Read>(file: &mut R, width: u32, height: u32) -> Result<Frame, String> {
    let context = mp4parse::read_avif(file, ParseStrictness::Normal).map_err(|error| match error {
        mp4parse::Error::Unsupported(what) => format!("File structure is not supported ({what})"),
        mp4parse::Error::UnexpectedEOF => INCOMPLETE.into(),
        _ => DAMAGED.into(),
    })?;
    let coded = context.primary_item_coded_data().ok_or_else(|| {
        if context.unsupported_features.contains(Feature::Grid) { "Images made of a grid of tiles are not supported" } else { DAMAGED }
    })?;
    let item = |data: &[u8], what: &str| -> Result<Planes, String> {
        let picture = decode_data(&mut decoder(width, height)?, data.to_vec()).ok_or_else(|| format!("{what} cannot be decoded"))?;
        if (picture.width(), picture.height()) != (width, height) {
            return Err(format!("{what} differs in size from the file header"));
        }
        Planes::new(picture)
    };
    let picture = item(coded, "Image")?;
    let opacity = context.alpha_item_coded_data().filter(|data| !data.is_empty()).map(|data| item(data, "Alpha image")).transpose()?;
    let opacity_view = opacity.as_ref().map(Planes::view).transpose()?;
    let data = avif_yuv::to_rgb(&picture.view()?, opacity_view.as_ref())?;
    Ok(Frame { width, height, channels: if opacity.is_some() { 4 } else { 3 }, data, delay_ms: 0 })
}

pub fn decode_sequence(path: &Path, sink: &mut dyn FnMut(Frame) -> bool) -> Result<(), String> {
    let mut file = File::open(path).map_err(read_error)?;
    let len = file.metadata().map_err(read_error)?.len();
    decode_from(&mut file, len, sink)
}

fn decode_from<R: Read + Seek>(file: &mut R, len: u64, sink: &mut dyn FnMut(Frame) -> bool) -> Result<(), String> {
    let scan = avif_boxes::scan(file, len)?;
    let mut header = scan.ftyp;
    header.extend_from_slice(&scan.moov.ok_or(NO_SEQUENCE)?);
    let movie = mp4parse::read_mp4(&mut Cursor::new(header)).map_err(|error| match error {
        mp4parse::Error::Unsupported(what) => format!("File structure is not supported ({what})"),
        _ => DAMAGED.into(),
    })?;

    let colour_track = movie
        .tracks
        .iter()
        .find(|track| matches!(track.track_type, TrackType::Picture | TrackType::Video) && is_av1(track).is_some())
        .ok_or(NO_SEQUENCE)?;
    let alpha_track = movie.tracks.iter().find(|track| {
        track.track_type == TrackType::AuxiliaryVideo
            && is_av1(track).is_some()
            && match (&track.tref, colour_track.track_id) {
                (Some(tref), Some(id)) => tref.has_auxl_reference(id),
                _ => false,
            }
    });
    let colour = samples(colour_track, len)?;
    let alpha = alpha_track.map(|track| samples(track, len)).transpose()?;
    if colour.places.is_empty() {
        return Err(NO_SEQUENCE.into());
    }
    if let Some(alpha) = &alpha && (alpha.places.len() != colour.places.len() || (alpha.width, alpha.height) != (colour.width, colour.height)) {
        return Err("Alpha frames differ in number or size from the color frames".into());
    }
    let timescale = colour_track.timescale.ok_or(DAMAGED)?.0;
    let runs = colour_track.stts.as_ref().ok_or(DAMAGED)?.samples.iter();
    let delays = delays(timescale, runs.map(|run| (run.sample_count, run.sample_delta)), colour.places.len())?;
    drop(movie);

    let mut colour_decoder = decoder(colour.width, colour.height)?;
    let mut alpha_decoder = alpha.as_ref().map(|alpha| decoder(alpha.width, alpha.height)).transpose()?;
    for (index, delay_ms) in delays.into_iter().enumerate() {
        let picture = Planes::new(decode(&mut colour_decoder, file, &colour, index)?)?;
        let opacity = match (&alpha, &mut alpha_decoder) {
            (Some(alpha), Some(decoder)) => Some(Planes::new(decode(decoder, file, alpha, index)?)?),
            _ => None,
        };
        let opacity_view = opacity.as_ref().map(Planes::view).transpose()?;
        let data = avif_yuv::to_rgb(&picture.view()?, opacity_view.as_ref())?;
        let frame = Frame {
            width: colour.width,
            height: colour.height,
            channels: if alpha.is_some() { 4 } else { 3 },
            data,
            delay_ms,
        };
        drop((picture, opacity));
        if !sink(frame) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    struct Row {
        path: String,
        width: u32,
        height: u32,
        frames: usize,
        orientation: u16,
        delays: Vec<u32>,
    }

    fn images() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images")
    }

    /// refid: 18
    fn manifest() -> Vec<Row> {
        let text = std::fs::read_to_string(images().join("manifest.tsv")).unwrap();
        let mut rows = Vec::new();
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields[1] != "AVIF" || (fields[0].starts_with("large/") && !images().join(fields[0]).exists()) {
                continue;
            }
            rows.push(Row {
                path: fields[0].into(),
                width: fields[2].parse().unwrap(),
                height: fields[3].parse().unwrap(),
                frames: fields[4].parse().unwrap(),
                orientation: fields[5].parse().unwrap(),
                delays: fields[6].split(',').filter_map(|delay| delay.parse().ok()).collect(),
            });
        }
        assert!(rows.len() >= 30, "the manifest lists {} AVIF files", rows.len());
        rows
    }

    fn read(row: &Row) -> Vec<u8> {
        std::fs::read(images().join(&row.path)).unwrap()
    }

    fn frames_of(bytes: &[u8]) -> Result<Vec<Frame>, String> {
        let mut frames = Vec::new();
        decode_from(&mut Cursor::new(bytes), bytes.len() as u64, &mut |frame| {
            frames.push(frame);
            true
        })?;
        Ok(frames)
    }

    struct Counting<R> {
        inner: R,
        bytes: u64,
    }

    impl<R: Read> Read for Counting<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let count = self.inner.read(buffer)?;
            self.bytes += count as u64;
            Ok(count)
        }
    }

    impl<R: Seek> Seek for Counting<R> {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(to)
        }
    }

    /// refid: 19
    fn header_bytes(bytes: &[u8]) -> u64 {
        let mut at = 0;
        let mut total = 0;
        while at < bytes.len() {
            let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            assert!(size >= 8, "box sizes of 0 and 1 do not occur in the test images");
            total += if &bytes[at + 4..at + 8] == b"mdat" { 8 } else { size as u64 };
            at += size;
        }
        total
    }

    #[test]
    fn probe_matches_the_manifest() {
        for row in manifest() {
            let info = probe(&images().join(&row.path)).unwrap_or_else(|error| panic!("{}: {error}", row.path));
            assert_eq!((info.width, info.height), (row.width, row.height), "{}", row.path);
            assert_eq!(info.animated, row.frames > 1, "{}", row.path);
            assert_eq!(info.orient.to_exif(), row.orientation, "{}", row.path);
        }
        let still = probe(&images().join("avif-still.avif")).unwrap();
        assert_eq!(still, AvifInfo { width: 240, height: 180, animated: false, orient: Orient::NORMAL });
    }

    #[test]
    fn exif_tag_counts_only_without_irot_and_imir() {
        assert_eq!(orientation(Some(6), None, None).to_exif(), 6);
        assert_eq!(orientation(Some(1), Some(1), None).to_exif(), 8);
        assert_eq!(orientation(Some(6), Some(0), None).to_exif(), 1);
        assert_eq!(orientation(Some(6), None, Some(1)).to_exif(), 2);
        assert_eq!(orientation(None, Some(3), None).to_exif(), 6);
        assert_eq!(orientation(None, None, None).to_exif(), 1);
    }

    #[test]
    fn manifest_covers_all_orientations_and_both_sources() {
        let rows = manifest();
        let mut seen: Vec<u16> = rows.iter().map(|row| row.orientation).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(rows.iter().any(|row| row.path == "avif-exif-1-irot-1.avif" && row.orientation == 8));
    }

    /// refid: 20
    #[test]
    fn probe_agrees_with_other_readers() {
        for row in manifest().iter().filter(|row| row.frames == 1) {
            let path = images().join(&row.path);
            let info = probe(&path).unwrap();
            assert_eq!(image::image_dimensions(&path).unwrap(), (info.width, info.height), "{}", row.path);
            let bytes = read(row);
            let scan = avif_boxes::scan(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
            let item = avif_boxes::read_meta(&scan.meta.unwrap()).unwrap();
            let context = mp4parse::read_avif(&mut Cursor::new(&bytes), mp4parse::ParseStrictness::Normal).unwrap();
            let turns = match context.image_rotation().unwrap() {
                mp4parse::ImageRotation::D0 => 0,
                mp4parse::ImageRotation::D90 => 1,
                mp4parse::ImageRotation::D180 => 2,
                mp4parse::ImageRotation::D270 => 3,
            };
            assert_eq!(item.turns.unwrap_or(0), turns, "{}", row.path);
        }
    }

    /// refid: 21
    #[test]
    fn orientation_puts_the_marks_right() {
        let marks = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
        let mut turned = 0;
        for row in manifest().iter().filter(|row| row.frames == 1) {
            let path = images().join(&row.path);
            let info = probe(&path).unwrap();
            let stored = image::open(&path).unwrap().to_rgb8();
            let (width, height) = info.orient.shown_size(info.width, info.height);
            let block = (width.min(height) / 6).max(2);
            let corners = [
                (block / 2, block / 2),
                (width - 1 - block / 2, block / 2),
                (block / 2, height - 1 - block / 2),
                (width - 1 - block / 2, height - 1 - block / 2),
            ];
            for ((x, y), mark) in corners.into_iter().zip(marks) {
                let (stored_x, stored_y) = info.orient.to_stored(x, y, info.width, info.height);
                let pure = stored.get_pixel(stored_x, stored_y).0.map(|value| if value >= 128 { 255 } else { 0 });
                assert_eq!(pure, mark, "{} at shown ({x}, {y})", row.path);
            }
            turned += usize::from(!info.orient.is_normal());
        }
        assert!(turned >= 9);
    }

    #[test]
    fn probe_reads_only_the_header() {
        let mut report = Vec::new();
        for row in manifest() {
            let bytes = read(&row);
            let mut counting = Counting { inner: Cursor::new(&bytes), bytes: 0 };
            probe_from(&mut counting, bytes.len() as u64).unwrap();
            let exif = counting.bytes.saturating_sub(header_bytes(&bytes));
            assert_eq!(exif > 0, row.path.contains("exif"), "{}: {} bytes read", row.path, counting.bytes);
            assert!(exif <= 4 + 8 + 2 + 12 * 16, "{}: {} bytes read", row.path, counting.bytes);
            report.push(format!("{}: {} of {} bytes read, {exif} of them Exif", row.path, counting.bytes, bytes.len()));
        }
        println!("{}", report.join("\n"));
    }

    /// refid: 22
    fn sample_entry_width(bytes: &[u8]) -> usize {
        let find = |from: usize, word: &[u8]| from + bytes[from..].windows(4).position(|window| window == word).unwrap();
        find(find(find(0, b"moov"), b"stsd"), b"av01") + 4 + 24
    }

    #[test]
    fn a_frame_larger_or_smaller_than_the_header_is_an_error() {
        let bytes = std::fs::read(images().join("avif-kinds/420-8-full-bt601.avif")).unwrap();
        let at = sample_entry_width(&bytes);
        assert_eq!(bytes[at..at + 4], [0, 96, 0, 72]);
        let mut wider = bytes.clone();
        wider[at + 1] = 97;
        assert_eq!(frames_of(&wider).err(), Some("Frame 1 differs in size from the file header".into()));
        let mut smaller = bytes.clone();
        smaller[at + 1] = 48;
        assert_eq!(frames_of(&smaller).err(), Some("Frame 1 cannot be decoded".into()));
    }

    #[test]
    fn every_cut_off_file_is_an_error() {
        for name in ["avif-still.avif", "avif-exif-6.avif", "avif-kinds/420-10-limited-bt601-alpha.avif"] {
            let bytes = std::fs::read(images().join(name)).unwrap();
            for length in 0..bytes.len() {
                let result = probe_from(&mut Cursor::new(&bytes[..length]), length as u64);
                assert!(result.is_err(), "{name} cut off after {length} bytes: {result:?}");
            }
            assert!(probe_from(&mut Cursor::new(&bytes), bytes.len() as u64).is_ok());
        }
        let name = "avif-kinds/420-10-limited-bt601-alpha.avif";
        let bytes = std::fs::read(images().join(name)).unwrap();
        for length in (0..bytes.len()).step_by(41) {
            assert!(frames_of(&bytes[..length]).is_err(), "{name} cut off after {length} bytes");
        }
        assert_eq!(frames_of(&bytes[..bytes.len() - 1]).err(), Some(INCOMPLETE.into()));
    }

    #[test]
    fn changed_bytes_do_not_panic() {
        for name in ["avif-exif-6.avif", "avif-kinds/444-8-full-bt709-alpha.avif"] {
            let bytes = std::fs::read(images().join(name)).unwrap();
            let header = header_bytes(&bytes) as usize;
            for at in 0..header {
                for change in [0xff, 0x01, 0x80] {
                    let mut changed = bytes.clone();
                    changed[at] ^= change;
                    let _ = probe_from(&mut Cursor::new(&changed), changed.len() as u64);
                    if at % 3 == 0 && change == 0xff {
                        let _ = frames_of(&changed);
                    }
                }
            }
            for at in (header..bytes.len()).step_by(29) {
                let mut changed = bytes.clone();
                changed[at] ^= 0xff;
                let _ = frames_of(&changed);
            }
        }
    }

    #[test]
    fn a_still_file_has_no_sequence() {
        let bytes = std::fs::read(images().join("avif-still.avif")).unwrap();
        assert_eq!(frames_of(&bytes).err(), Some(NO_SEQUENCE.into()));
        let jpeg = std::fs::read(images().join("jpeg-baseline.jpg")).unwrap();
        assert_eq!(frames_of(&jpeg).err(), Some(avif_boxes::NOT_AVIF.into()));
        assert_eq!(probe(&images().join("text-file.jpg")).err(), Some(avif_boxes::NOT_AVIF.into()));
        assert!(probe(&images().join("no-such-file.avif")).unwrap_err().starts_with("File cannot be read"));
    }

    #[test]
    fn the_sink_can_stop_early() {
        let mut count = 0;
        let result = decode_sequence(&images().join("avif-animated.avif"), &mut |_| {
            count += 1;
            count < 2
        });
        assert_eq!((result, count), (Ok(()), 2));
    }

    #[test]
    fn delays_follow_the_exact_time() {
        assert_eq!(delays(30, [(1, 1), (1, 2), (1, 3)].into_iter(), 3), Ok(vec![33, 67, 100]));
        let film = delays(30, [(90, 1)].into_iter(), 90).unwrap();
        assert_eq!(film.iter().sum::<u32>(), 3000);
        assert!(film.iter().all(|delay| (33..=34).contains(delay)));
        assert_eq!(delays(90000, [(2, 1)].into_iter(), 2), Ok(vec![1, 1]));
        assert_eq!(delays(1000, [(2, 40)].into_iter(), 3), Err(DAMAGED.into()));
        assert_eq!(delays(0, [(2, 40)].into_iter(), 2), Err(DAMAGED.into()));
        assert_eq!(delays(1, [(u32::MAX, u32::MAX)].into_iter(), 2), Ok(vec![u32::MAX, u32::MAX]));
    }

    /// refid: 23
    fn avifdec_durations(path: &Path) -> (Vec<u64>, u64) {
        let output = Command::new("avifdec").arg("--info").arg(path).output().expect("avifdec is not installed");
        let text = String::from_utf8(output.stdout).unwrap();
        let number_before = |line: &str, word: &str| -> u64 {
            let head = &line[..line.find(word).unwrap()];
            head.rsplit(|c: char| !c.is_ascii_digit()).find(|part| !part.is_empty()).unwrap().parse().unwrap()
        };
        let mut timescale = 0;
        let mut durations = Vec::new();
        for line in text.lines() {
            if line.contains("timescales per second") {
                timescale = number_before(line, " timescales per second");
            } else if let Some(at) = line.find("[duration") {
                durations.push(number_before(&line[at..], " timescales)"));
            }
        }
        (durations, timescale)
    }

    /// refid: 24
    fn compare_with_avifdec(row: &Row, folder: &Path) -> u32 {
        let path = images().join(&row.path);
        let frames = frames_of(&read(row)).unwrap_or_else(|error| panic!("{}: {error}", row.path));
        assert_eq!(frames.len(), row.frames, "{}", row.path);
        let delays: Vec<u32> = frames.iter().map(|frame| frame.delay_ms).collect();
        assert_eq!(delays, row.delays, "{}", row.path);
        let (durations, timescale) = avifdec_durations(&path);
        assert_eq!(durations.len(), frames.len(), "{}", row.path);
        for (delay, duration) in delays.iter().zip(&durations) {
            let (exact, ours) = (duration * 1000, u64::from(*delay) * timescale);
            assert!(exact.abs_diff(ours) < timescale, "{}: {delay} ms for {duration}/{timescale} s", row.path);
        }

        let stem = folder.join(row.path.replace(['/', '.'], "-"));
        let status = Command::new("avifdec")
            .args(["-j", "1", "-d", "16", "-u", "bilinear", "--index", "all"])
            .arg(&path)
            .arg(stem.with_extension("png"))
            .output()
            .expect("avifdec is not installed");
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        let mut largest = 0;
        for (index, frame) in frames.iter().enumerate() {
            let name = format!("{}-{index:010}.png", stem.file_name().unwrap().to_str().unwrap());
            assert_eq!((frame.width, frame.height), (row.width, row.height), "{}", row.path);
            largest = largest.max(difference(row, frame, &image::open(folder.join(name)).unwrap()));
        }
        largest
    }

    /// The largest difference of `frame` to the 16-bit `reference`, in units of 1/257 of an 8-bit step.
    fn difference(row: &Row, frame: &Frame, reference: &image::DynamicImage) -> u32 {
        assert_eq!((reference.width(), reference.height()), (frame.width, frame.height), "{}", row.path);
        assert_eq!(frame.channels == 4, reference.color().has_alpha(), "{}", row.path);
        let theirs: Vec<u16> = if frame.channels == 4 { reference.to_rgba16().into_raw() } else { reference.to_rgb16().into_raw() };
        assert_eq!(frame.data.len(), theirs.len(), "{}", row.path);
        frame.data.iter().zip(&theirs).map(|(ours, theirs)| (u32::from(*ours) * 257).abs_diff(u32::from(*theirs))).max().unwrap_or(0)
    }

    /// refid: 25
    const TOLERANCE: u32 = 129;

    #[test]
    fn frames_match_avifdec() {
        let folder = std::env::temp_dir().join(format!("pixelview-avif-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut report = Vec::new();
        let mut kinds = 0;
        for row in manifest().iter().filter(|row| row.frames > 1) {
            let largest = compare_with_avifdec(row, &folder);
            report.push(format!("{}: {:.4} of an 8-bit step", row.path, f64::from(largest) / 257.0));
            assert!(largest <= TOLERANCE, "{}: {largest}/257", row.path);
            kinds += usize::from(row.path.starts_with("avif-kinds/"));
        }
        std::fs::remove_dir_all(&folder).unwrap();
        println!("{}", report.join("\n"));
        assert!(kinds >= 15);
    }

    /// Returns `frame` turned and mirrored as `orient` shows it.
    fn shown(frame: &Frame, orient: Orient) -> Frame {
        let (width, height) = orient.shown_size(frame.width, frame.height);
        let channels = usize::from(frame.channels);
        let mut data = Vec::with_capacity(frame.data.len());
        for y in 0..height {
            for x in 0..width {
                let (stored_x, stored_y) = orient.to_stored(x, y, frame.width, frame.height);
                let at = (stored_y as usize * frame.width as usize + stored_x as usize) * channels;
                data.extend_from_slice(&frame.data[at..at + channels]);
            }
        }
        Frame { width, height, data, ..*frame }
    }

    /// Compares each still image with avifdec, and for the report also what the image crate
    /// decodes from it. avifdec applies irot and imir, not the EXIF orientation.
    #[test]
    fn stills_match_avifdec() {
        let folder = std::env::temp_dir().join(format!("pixelview-avif-still-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut report = Vec::new();
        let mut stills = 0;
        for row in manifest().iter().filter(|row| row.frames == 1) {
            let path = images().join(&row.path);
            let info = probe(&path).unwrap();
            assert!(!info.animated, "{}", row.path);
            let frame = decode_still(&path, info.width, info.height).unwrap_or_else(|error| panic!("{}: {error}", row.path));
            let output = folder.join(row.path.replace(['/', '.'], "-")).with_extension("png");
            let status = Command::new("avifdec")
                .args(["-j", "1", "-d", "16", "-u", "bilinear"])
                .arg(&path)
                .arg(&output)
                .output()
                .expect("avifdec is not installed");
            assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
            let reference = image::open(&output).unwrap();
            let bytes = read(row);
            let scan = avif_boxes::scan(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
            let item = avif_boxes::read_meta(scan.meta.as_ref().unwrap()).unwrap();
            let transform = container_orient(item.turns, item.mirror);
            let largest = difference(row, &shown(&frame, transform), &reference);
            let decoded = image::open(&path).unwrap();
            let theirs = if frame.channels == 4 { decoded.to_rgba8().into_raw() } else { decoded.to_rgb8().into_raw() };
            let crate_frame = shown(&Frame { data: theirs, ..frame }, transform);
            report.push(format!(
                "{}: {:.4} of an 8-bit step, the image crate {:.4}",
                row.path,
                f64::from(largest) / 257.0,
                f64::from(difference(row, &crate_frame, &reference)) / 257.0
            ));
            assert!(largest <= TOLERANCE, "{}: {largest}/257", row.path);
            stills += 1;
        }
        std::fs::remove_dir_all(&folder).unwrap();
        println!("{}", report.join("\n"));
        assert!(stills >= 14);
    }
}
