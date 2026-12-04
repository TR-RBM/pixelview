use std::ffi::OsString;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::Path;

use image::codecs::avif::{AvifDecoder, AvifEncoder};
use image::codecs::bmp::{BmpDecoder, BmpEncoder};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::ico::{IcoDecoder, IcoEncoder, IcoFrame};
use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::codecs::png::{PngDecoder, PngEncoder};
use image::codecs::tiff::{TiffDecoder, TiffEncoder};
use image::codecs::webp::{WebPDecoder, WebPEncoder};
use image::{AnimationDecoder, ColorType, DynamicImage, ExtendedColorType, Frame, ImageDecoder, ImageEncoder};

use crate::orient::Orient;
use crate::tone::Adjust;
use crate::{save_avif, save_gif, save_jpeg, save_png, save_tiff, save_webp};

pub struct SaveRequest<'a> {
    pub path: &'a Path,
    /// Orientation the file asks for now.
    pub file_orient: Orient,
    /// Orientation the view shows: `file_orient` followed by the user's rotations.
    pub view_orient: Orient,
    pub adjust: Adjust,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saved {
    Unchanged,
    OrientationTag,
    Pixels,
}

/// The fastest speed of the encoder: 12 megapixels take 6.9 s on one core, speed 4 takes 42 s for a file 22 % smaller.
const AVIF_SPEED: u8 = 10;
/// The quality the image crate itself uses for AVIF; the quality of the original is not read.
const AVIF_QUALITY: u8 = 80;
const GIF_COLORS: usize = 256;
const ICO_ENTRY: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Jpeg,
    Png,
    Gif,
    WebP,
    Bmp,
    Tiff,
    Avif,
    Ico,
}

fn format_of(data: &[u8]) -> Option<Format> {
    let is_avif = || {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let brands = data.get(8..size)?;
        (data.get(4..8)? == b"ftyp" && brands.chunks_exact(4).any(|brand| matches!(brand, b"avif" | b"avis")))
            .then_some(Format::Avif)
    };
    match data {
        [0xFF, 0xD8, 0xFF, ..] => Some(Format::Jpeg),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => Some(Format::Png),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(Format::Gif),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(Format::WebP),
        [b'B', b'M', ..] => Some(Format::Bmp),
        [b'I', b'I', 42 | 43, 0, ..] | [b'M', b'M', 0, 42 | 43, ..] => Some(Format::Tiff),
        [0, 0, 1 | 2, 0, ..] => Some(Format::Ico),
        _ => is_avif(),
    }
}

struct Pixels {
    width: u32,
    height: u32,
    color: ColorType,
    data: Vec<u8>,
}

impl Pixels {
    fn of(image: DynamicImage) -> Pixels {
        Pixels { width: image.width(), height: image.height(), color: image.color(), data: image.into_bytes() }
    }

    fn kind(&self) -> ExtendedColorType {
        self.color.into()
    }

    fn oriented(self, orient: Orient) -> Pixels {
        if orient.is_normal() {
            return self;
        }
        let size = usize::from(self.color.bytes_per_pixel());
        let (width, height) = orient.shown_size(self.width, self.height);
        let mut data = Vec::with_capacity(self.data.len());
        for y in 0..height {
            for x in 0..width {
                let (stored_x, stored_y) = orient.to_stored(x, y, self.width, self.height);
                let at = (stored_y as usize * self.width as usize + stored_x as usize) * size;
                data.extend_from_slice(&self.data[at..at + size]);
            }
        }
        Pixels { width, height, color: self.color, data }
    }

    /// Applies the curve to the colour channels at the bit depth of the image; alpha stays.
    fn adjusted(mut self, adjust: Adjust) -> Pixels {
        if adjust.is_unchanged() {
            return self;
        }
        let channels = usize::from(self.color.channel_count());
        let colors = if self.color.has_alpha() { channels - 1 } else { channels };
        let sample = usize::from(self.color.bytes_per_pixel()) / channels;
        match sample {
            1 => {
                let table = adjust.lut();
                for pixel in self.data.chunks_exact_mut(channels) {
                    for value in &mut pixel[..colors] {
                        *value = table[usize::from(*value)];
                    }
                }
            }
            2 => {
                let top = f64::from(u16::MAX);
                let table: Vec<u16> =
                    (0..=u16::MAX).map(|value| (adjust.map(f64::from(value) / top) * top).round() as u16).collect();
                for pixel in self.data.chunks_exact_mut(channels * 2) {
                    for value in pixel[..colors * 2].chunks_exact_mut(2) {
                        let mapped = table[usize::from(u16::from_ne_bytes([value[0], value[1]]))];
                        value.copy_from_slice(&mapped.to_ne_bytes());
                    }
                }
            }
            _ => {
                for pixel in self.data.chunks_exact_mut(channels * 4) {
                    for value in pixel[..colors * 4].chunks_exact_mut(4) {
                        let mapped = adjust.map(f64::from(f32::from_ne_bytes([value[0], value[1], value[2], value[3]])));
                        value.copy_from_slice(&(mapped as f32).to_ne_bytes());
                    }
                }
            }
        }
        self
    }
}

fn changes(adjust: Adjust) -> &'static str {
    match (adjust.brightness != 0 || adjust.contrast != 0, adjust.invert) {
        (true, true) => "adjustments and effects",
        (false, true) => "effects",
        _ => "adjustments",
    }
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("Save failed: {error}")
}

fn decode(decoder: impl ImageDecoder, request: &SaveRequest) -> Result<Pixels, String> {
    let image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    Ok(Pixels::of(image).oriented(request.view_orient).adjusted(request.adjust))
}

fn png(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    let decoder = PngDecoder::new(Cursor::new(original)).map_err(failed)?;
    if decoder.is_apng().map_err(failed)? {
        return Err("Save not supported: animated PNG".into());
    }
    let pixels = decode(decoder, request)?;
    let mut encoded = Vec::new();
    PngEncoder::new(&mut encoded).write_image(&pixels.data, pixels.width, pixels.height, pixels.kind()).map_err(failed)?;
    save_png::with_metadata_of(&encoded, original, pixels.width, pixels.height, request.view_orient.transpose)
}

fn bmp(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    let pixels = decode(BmpDecoder::new(Cursor::new(original)).map_err(failed)?, request)?;
    let mut encoded = Vec::new();
    BmpEncoder::new(&mut encoded).write_image(&pixels.data, pixels.width, pixels.height, pixels.kind()).map_err(failed)?;
    Ok(encoded)
}

fn tiff(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    save_tiff::check(original)?;
    let mut decoder = TiffDecoder::new(Cursor::new(original)).map_err(failed)?;
    if matches!(decoder.original_color_type(), ExtendedColorType::Cmyk8 | ExtendedColorType::Cmyk16) {
        return Err("Save not supported: CMYK TIFF".into());
    }
    let profile = decoder.icc_profile().map_err(failed)?;
    let pixels = decode(decoder, request)?;
    let mut encoded = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut encoded);
    if let Some(profile) = profile {
        encoder.set_icc_profile(profile).map_err(failed)?;
    }
    encoder.write_image(&pixels.data, pixels.width, pixels.height, pixels.kind()).map_err(failed)?;
    save_tiff::with_metadata_of(encoded.into_inner(), original, request.view_orient.transpose)
}

fn gif(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    let decoder = GifDecoder::new(Cursor::new(original)).map_err(failed)?;
    let frames = decoder.into_frames().collect_frames().map_err(failed)?;
    if frames.is_empty() {
        return Err("Save failed: damaged GIF file".into());
    }
    let mut encoded = Vec::new();
    let mut encoder = GifEncoder::new(&mut encoded);
    match save_gif::loop_count(original) {
        Some(0) => encoder.set_repeat(Repeat::Infinite).map_err(failed)?,
        Some(count) => encoder.set_repeat(Repeat::Finite(count)).map_err(failed)?,
        None => {}
    }
    for frame in frames {
        let delay = frame.delay();
        let buffer = frame.into_buffer();
        let pixels = Pixels { width: buffer.width(), height: buffer.height(), color: ColorType::Rgba8, data: buffer.into_raw() }
            .oriented(request.view_orient)
            .adjusted(request.adjust);
        let mut colors = std::collections::BTreeSet::new();
        let fits = pixels.data.chunks_exact(4).all(|pixel| {
            colors.insert(if pixel[3] == 0 { [0; 4] } else { [pixel[0], pixel[1], pixel[2], 255] });
            colors.len() <= GIF_COLORS
        });
        if !fits {
            return Err("Save not supported: GIF frame with more than 256 colors".into());
        }
        let buffer = image::RgbaImage::from_raw(pixels.width, pixels.height, pixels.data).expect("buffer of the frame size");
        encoder.encode_frame(Frame::from_parts(buffer, 0, 0, delay)).map_err(failed)?;
    }
    drop(encoder);
    Ok(encoded)
}

/// The image crate decodes one entry of an ICO file, so each entry is decoded as a file of its own.
fn ico(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    const DAMAGED: &str = "Save failed: damaged ICO file";
    if original.get(2) == Some(&2) {
        return Err("Save not supported: cursor file".into());
    }
    let count = usize::from(u16::from_le_bytes([*original.get(4).ok_or(DAMAGED)?, *original.get(5).ok_or(DAMAGED)?]));
    let mut frames = Vec::new();
    for index in 0..count {
        let entry = original.get(6 + index * ICO_ENTRY..6 + (index + 1) * ICO_ENTRY).ok_or(DAMAGED)?;
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let mut single = vec![0, 0, 1, 0, 1, 0];
        single.extend_from_slice(&entry[..12]);
        single.extend_from_slice(&((6 + ICO_ENTRY) as u32).to_le_bytes());
        single.extend_from_slice(original.get(offset..offset + size).ok_or(DAMAGED)?);
        let pixels = decode(IcoDecoder::new(Cursor::new(single)).map_err(failed)?, request)?;
        frames.push(IcoFrame::as_png(&pixels.data, pixels.width, pixels.height, pixels.kind()).map_err(failed)?);
    }
    let mut encoded = Vec::new();
    IcoEncoder::new(&mut encoded).encode_images(&frames).map_err(failed)?;
    Ok(encoded)
}

fn webp(original: &[u8], request: &SaveRequest, animated: bool) -> Result<Vec<u8>, String> {
    if animated {
        return Err(if request.adjust.is_unchanged() {
            "Save not supported: rotation of animated lossless WebP".into()
        } else {
            format!("Save not supported: {} on animated WebP", changes(request.adjust))
        });
    }
    let pixels = decode(WebPDecoder::new(Cursor::new(original)).map_err(failed)?, request)?;
    let mut encoded = Vec::new();
    WebPEncoder::new_lossless(&mut encoded)
        .write_image(&pixels.data, pixels.width, pixels.height, pixels.kind())
        .map_err(failed)?;
    save_webp::with_metadata_of(&encoded, original, pixels.width, pixels.height)
}

fn jpeg(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    if save_jpeg::components(original) == Some(4) {
        return Err(format!("Save not supported: {} on CMYK JPEG", changes(request.adjust)));
    }
    let quality = save_jpeg::quality(original).ok_or("Save failed: damaged JPEG file")?;
    let pixels = decode(JpegDecoder::new(Cursor::new(original)).map_err(failed)?, request)?;
    let mut encoded = Vec::new();
    JpegEncoder::new_with_quality(&mut encoded, quality)
        .write_image(&pixels.data, pixels.width, pixels.height, pixels.kind())
        .map_err(failed)?;
    save_jpeg::with_metadata_of(&encoded, original, pixels.width, pixels.height, request.view_orient.transpose)
}

fn avif(original: &[u8], request: &SaveRequest) -> Result<Vec<u8>, String> {
    if save_avif::is_animated(original) {
        return Err(format!("Save not supported: {} on animated AVIF", changes(request.adjust)));
    }
    let decoder = AvifDecoder::new(Cursor::new(original)).map_err(failed)?;
    if decoder.color_type() != ColorType::Rgba8 {
        return Err(format!("Save not supported: {} on AVIF with more than 8 bits per channel", changes(request.adjust)));
    }
    let pixels = decode(decoder, request)?;
    let mut encoded = Vec::new();
    AvifEncoder::new_with_speed_quality(&mut encoded, AVIF_SPEED, AVIF_QUALITY)
        .write_image(&pixels.data, pixels.width, pixels.height, pixels.kind())
        .map_err(failed)?;
    save_avif::with_metadata_of(&encoded, original, pixels.width, pixels.height)
}

fn build(original: &[u8], request: &SaveRequest) -> Result<(Vec<u8>, Saved), String> {
    let format = format_of(original).ok_or("Save not supported: file format")?;
    let (lossy, animated) = match format {
        Format::Jpeg | Format::Avif => (true, false),
        Format::WebP => {
            let kind = save_webp::kind(original)?;
            (kind.lossy, kind.animated)
        }
        _ => (false, false),
    };
    if lossy && request.adjust.is_unchanged() {
        let exif = request.view_orient.to_exif();
        let bytes = match format {
            Format::Jpeg => save_jpeg::set_orientation(original, exif),
            Format::WebP => save_webp::set_orientation(original, exif),
            _ => save_avif::set_orientation(original, request.view_orient),
        };
        return Ok((bytes?, Saved::OrientationTag));
    }
    let bytes = match format {
        Format::Jpeg => jpeg(original, request),
        Format::Png => png(original, request),
        Format::Gif => gif(original, request),
        Format::WebP => webp(original, request, animated),
        Format::Bmp => bmp(original, request),
        Format::Tiff => tiff(original, request),
        Format::Avif => avif(original, request),
        Format::Ico => ico(original, request),
    };
    Ok((bytes?, Saved::Pixels))
}

/// Writes a temporary file in the folder of the original and renames it over the original: after any error the
/// original is the old file as a whole.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut name = OsString::from(".");
    name.push(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = folder.join(name);
    let written = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        file.write_all(bytes)?;
        let mode = fs::metadata(path)?.permissions();
        if file.metadata()?.permissions() != mode {
            file.set_permissions(mode)?;
        }
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    match written {
        // The file is renamed also on a file system that cannot sync a folder.
        Ok(()) => drop(fs::File::open(folder).and_then(|folder| folder.sync_all())),
        Err(_) => drop(fs::remove_file(&temporary)),
    }
    written
}

pub fn save(request: &SaveRequest) -> Result<Saved, String> {
    if request.view_orient == request.file_orient && request.adjust.is_unchanged() {
        return Ok(Saved::Unchanged);
    }
    let name = request.path.file_name().unwrap_or(request.path.as_os_str()).to_string_lossy().into_owned();
    let io_failed = |error: io::Error| {
        let text = error.to_string();
        format!("Save failed: {name}: {}", text.split(" (os error").next().unwrap_or(&text))
    };
    let path = fs::canonicalize(request.path).map_err(io_failed)?;
    fs::OpenOptions::new().write(true).open(&path).map_err(io_failed)?;
    let original = fs::read(&path).map_err(io_failed)?;
    let (bytes, saved) = build(&original, request)?;
    replace(&path, &bytes).map_err(io_failed)?;
    Ok(saved)
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
