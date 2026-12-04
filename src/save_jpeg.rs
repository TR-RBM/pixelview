use crate::save_exif;

const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const SOS: u8 = 0xDA;
const DQT: u8 = 0xDB;
const APP0: u8 = 0xE0;
const APP1: u8 = 0xE1;
const APP2: u8 = 0xE2;
const APP14: u8 = 0xEE;
const APP15: u8 = 0xEF;
const COM: u8 = 0xFE;
const EXIF_ID: &[u8] = b"Exif\0\0";
const JFIF_ID: &[u8] = b"JFIF\0";
const MPF_ID: &[u8] = b"MPF\0";
const MAX_PAYLOAD: usize = 0xFFFF - 2;

const DAMAGED: &str = "Save failed: damaged JPEG file";

/// Table K.1 of ITU-T T.81 (luminance quantization), the base that libjpeg and the image crate scale.
const STANDARD_LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29,
    51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120,
    101, 72, 92, 95, 98, 112, 100, 103, 99,
];

#[derive(Clone, Copy)]
struct Segment {
    marker: u8,
    start: usize,
    end: usize,
}

impl Segment {
    fn payload<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        &data[self.start + 4..self.end]
    }

    fn has_id(&self, data: &[u8], marker: u8, id: &[u8]) -> bool {
        self.marker == marker && self.payload(data).starts_with(id)
    }

    fn is_frame_header(&self) -> bool {
        matches!(self.marker, 0xC0..=0xCF) && !matches!(self.marker, 0xC4 | 0xC8 | 0xCC)
    }
}

/// The segments between SOI and the first scan, and the offset where they end.
fn header(data: &[u8]) -> Result<(Vec<Segment>, usize), String> {
    if data.get(..2) != Some(&[0xFF, SOI]) {
        return Err(DAMAGED.into());
    }
    let mut segments = Vec::new();
    let mut at = 2;
    loop {
        if data.get(at) != Some(&0xFF) {
            return Err(DAMAGED.into());
        }
        while data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = *data.get(at + 1).ok_or(DAMAGED)?;
        if marker == SOS || marker == EOI {
            return Ok((segments, at));
        }
        let length = usize::from(u16::from_be_bytes([
            *data.get(at + 2).ok_or(DAMAGED)?,
            *data.get(at + 3).ok_or(DAMAGED)?,
        ]));
        let end = at + 2 + length;
        if length < 2 || end > data.len() {
            return Err(DAMAGED.into());
        }
        segments.push(Segment { marker, start: at, end });
        at = end;
    }
}

fn push_segment(out: &mut Vec<u8>, marker: u8, parts: &[&[u8]]) -> Result<(), String> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    if length > MAX_PAYLOAD {
        return Err("Save not supported: EXIF block above 64 KB".into());
    }
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((length + 2) as u16).to_be_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    Ok(())
}

pub fn set_orientation(data: &[u8], value: u16) -> Result<Vec<u8>, String> {
    let (segments, _) = header(data)?;
    let mut out = Vec::with_capacity(data.len() + 64);
    let (at, rest, tiff) = match segments.iter().find(|segment| segment.has_id(data, APP1, EXIF_ID)) {
        Some(segment) => {
            let mut tiff = segment.payload(data)[EXIF_ID.len()..].to_vec();
            save_exif::set_orientation(&mut tiff, value)?;
            (segment.start, segment.end, tiff)
        }
        None => {
            let at = segments.iter().take_while(|segment| segment.marker == APP0).last().map_or(2, |last| last.end);
            (at, at, save_exif::minimal(value))
        }
    };
    let grows = at + 4 + EXIF_ID.len() + tiff.len() != rest;
    let multi_picture_before =
        segments.iter().any(|segment| segment.start < at && segment.has_id(data, APP2, MPF_ID));
    if grows && multi_picture_before {
        return Err("Save not supported: Multi-Picture Format block before the EXIF block".into());
    }
    out.extend_from_slice(&data[..at]);
    push_segment(&mut out, APP1, &[EXIF_ID, &tiff])?;
    out.extend_from_slice(&data[rest..]);
    Ok(out)
}

pub fn components(data: &[u8]) -> Option<u8> {
    let (segments, _) = header(data).ok()?;
    let frame = segments.iter().find(|segment| segment.is_frame_header())?;
    frame.payload(data).get(5).copied()
}

fn scaled_luma_sum(quality: u32) -> u32 {
    let scale = if quality < 50 { 5000 / quality } else { 200 - quality * 2 };
    STANDARD_LUMA.iter().map(|base| ((u32::from(*base) * scale + 50) / 100).clamp(1, 255)).sum()
}

/// The lowest quality whose scaled standard table quantizes on average no coarser than the luminance table of
/// the file. For a file written by libjpeg or the image crate this is the quality it was written with.
pub fn quality(data: &[u8]) -> Option<u8> {
    let (segments, _) = header(data).ok()?;
    let frame = segments.iter().find(|segment| segment.is_frame_header())?;
    let luma_table = *frame.payload(data).get(8)?;
    let mut luma_sum = None;
    for segment in segments.iter().filter(|segment| segment.marker == DQT) {
        let mut rest = segment.payload(data);
        while let Some((head, values)) = rest.split_first() {
            let wide = head >> 4 != 0;
            let size = if wide { 128 } else { 64 };
            let table = values.get(..size)?;
            if head & 0x0F == luma_table {
                luma_sum = Some(if wide {
                    table.chunks_exact(2).map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]]))).sum::<u32>()
                } else {
                    table.iter().map(|value| u32::from(*value)).sum()
                });
            }
            rest = &values[size..];
        }
    }
    let luma_sum = luma_sum?;
    (1..=100u8).find(|quality| scaled_luma_sum(u32::from(*quality)) <= luma_sum)
}

fn jfif_segment(original: &[u8], swap_density: bool) -> Option<Vec<u8>> {
    let mut jfif = original.get(..JFIF_ID.len() + 7)?.to_vec();
    if swap_density {
        let (x, y) = jfif[JFIF_ID.len() + 3..JFIF_ID.len() + 7].split_at_mut(2);
        x.swap_with_slice(y);
    }
    jfif.extend_from_slice(&[0, 0]);
    Some(jfif)
}

/// The encoded image with the metadata segments of the original in front of it. Left out: the Adobe segment
/// (it names another colour transform) and the Multi-Picture Format block (its offsets point behind the old image).
pub fn with_metadata_of(
    encoded: &[u8],
    original: &[u8],
    width: u32,
    height: u32,
    swap_density: bool,
) -> Result<Vec<u8>, String> {
    let (old_segments, _) = header(original)?;
    let (new_segments, _) = header(encoded)?;
    let body = new_segments.iter().find(|segment| !matches!(segment.marker, APP0..=APP15)).ok_or(DAMAGED)?.start;
    let mut out = vec![0xFF, SOI];
    match old_segments.iter().find(|segment| segment.has_id(original, APP0, JFIF_ID)) {
        Some(segment) => {
            let jfif = jfif_segment(segment.payload(original), swap_density).ok_or(DAMAGED)?;
            push_segment(&mut out, APP0, &[&jfif])?;
        }
        None => out.extend_from_slice(&encoded[2..body]),
    }
    for segment in &old_segments {
        let payload = segment.payload(original);
        match segment.marker {
            APP1 if payload.starts_with(EXIF_ID) => {
                let mut tiff = payload[EXIF_ID.len()..].to_vec();
                save_exif::fit_to_new_pixels(&mut tiff, width, height);
                push_segment(&mut out, APP1, &[EXIF_ID, &tiff])?;
            }
            APP2 if payload.starts_with(MPF_ID) => {}
            APP0 | APP14 => {}
            APP1..=APP15 | COM => out.extend_from_slice(&original[segment.start..segment.end]),
            _ => {}
        }
    }
    out.extend_from_slice(&encoded[body..]);
    Ok(out)
}
