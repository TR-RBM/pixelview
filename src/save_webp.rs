use std::borrow::Cow;

use crate::save_exif;

const DAMAGED: &str = "Save failed: damaged WebP file";
const EXIF_PREFIX: &[u8] = b"Exif\0\0";
const HEADER: usize = 12;
const FLAG_ICC: u8 = 0x20;
const FLAG_ALPHA: u8 = 0x10;
const FLAG_EXIF: u8 = 0x08;
const FLAG_XMP: u8 = 0x04;
const FRAME_HEADER: usize = 16;

struct Chunk<'a> {
    id: [u8; 4],
    payload: Cow<'a, [u8]>,
}

pub struct Kind {
    pub animated: bool,
    pub lossy: bool,
}

fn chunks(mut data: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let mut list = Vec::new();
    while !data.is_empty() {
        let head = data.get(..8).ok_or(DAMAGED)?;
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let payload = data.get(8..8 + size).ok_or(DAMAGED)?;
        list.push(Chunk { id: [head[0], head[1], head[2], head[3]], payload: Cow::Borrowed(payload) });
        data = data.get(8 + size + size % 2..).unwrap_or(&[]);
    }
    Ok(list)
}

fn file_chunks(file: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    if file.len() < HEADER || &file[..4] != b"RIFF" || &file[8..12] != b"WEBP" {
        return Err(DAMAGED.into());
    }
    let size = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
    let end = (size + 8).clamp(HEADER, file.len());
    chunks(&file[HEADER..end])
}

fn write(list: &[Chunk]) -> Result<Vec<u8>, String> {
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    for chunk in list {
        out.extend_from_slice(&chunk.id);
        let size = u32::try_from(chunk.payload.len()).map_err(|_| DAMAGED)?;
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&chunk.payload);
        if chunk.payload.len() % 2 == 1 {
            out.push(0);
        }
    }
    let size = u32::try_from(out.len() - 8).map_err(|_| DAMAGED)?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

pub fn kind(file: &[u8]) -> Result<Kind, String> {
    let list = file_chunks(file)?;
    let mut frames = Vec::new();
    for chunk in list.iter().filter(|chunk| &chunk.id == b"ANMF") {
        frames.extend(chunks(chunk.payload.get(FRAME_HEADER..).ok_or(DAMAGED)?)?);
    }
    let animated = !frames.is_empty();
    let images = if animated { &frames } else { &list };
    let lossy = images.iter().any(|chunk| &chunk.id == b"VP8 ");
    if !lossy && !images.iter().any(|chunk| &chunk.id == b"VP8L") {
        return Err(DAMAGED.into());
    }
    Ok(Kind { animated, lossy })
}

/// Canvas size and alpha flag from the bitstream header of a file in the simple format.
fn canvas(list: &[Chunk]) -> Option<(u32, u32, bool)> {
    let image = list.iter().find(|chunk| matches!(&chunk.id, b"VP8 " | b"VP8L"))?;
    let data = &image.payload;
    if &image.id == b"VP8L" {
        let bits = u32::from_le_bytes(data.get(1..5)?.try_into().ok()?);
        Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1, (bits >> 28) & 1 == 1))
    } else {
        let width = u16::from_le_bytes([*data.get(6)?, *data.get(7)?]) & 0x3FFF;
        let height = u16::from_le_bytes([*data.get(8)?, *data.get(9)?]) & 0x3FFF;
        Some((u32::from(width), u32::from(height), false))
    }
}

fn set(list: &mut Vec<Chunk>, id: &[u8; 4], payload: Option<Vec<u8>>) {
    let payload = payload.map(Cow::Owned);
    let Some(payload) = payload else { return };
    if let Some(chunk) = list.iter_mut().find(|chunk| &chunk.id == id) {
        chunk.payload = payload;
        return;
    }
    let chunk = Chunk { id: *id, payload };
    match id {
        b"ICCP" => list.insert(1, chunk),
        b"EXIF" => {
            let at = list.iter().position(|chunk| &chunk.id == b"XMP ").unwrap_or(list.len());
            list.insert(at, chunk);
        }
        _ => list.push(chunk),
    }
}

fn add_header(list: &mut Vec<Chunk>) -> Result<(), String> {
    if list.first().is_some_and(|chunk| &chunk.id == b"VP8X") {
        return Ok(());
    }
    let (width, height, alpha) = canvas(list).ok_or(DAMAGED)?;
    let mut payload = vec![if alpha { FLAG_ALPHA } else { 0 }, 0, 0, 0];
    payload.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    payload.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    list.insert(0, Chunk { id: *b"VP8X", payload: Cow::Owned(payload) });
    Ok(())
}

/// Writes the extended format: a VP8X chunk in front whose flags name the metadata chunks that follow.
fn extended(mut list: Vec<Chunk>) -> Result<Vec<u8>, String> {
    add_header(&mut list)?;
    let mut flags = *list[0].payload.first().ok_or(DAMAGED)?;
    for (id, flag) in [(b"ICCP", FLAG_ICC), (b"EXIF", FLAG_EXIF), (b"XMP ", FLAG_XMP)] {
        if list.iter().any(|chunk| &chunk.id == id) {
            flags |= flag;
        } else {
            flags &= !flag;
        }
    }
    list[0].payload.to_mut()[0] = flags;
    write(&list)
}

fn tiff_start(payload: &[u8]) -> usize {
    if payload.starts_with(EXIF_PREFIX) { EXIF_PREFIX.len() } else { 0 }
}

pub fn set_orientation(file: &[u8], value: u16) -> Result<Vec<u8>, String> {
    let mut list = file_chunks(file)?;
    let payload = match list.iter().find(|chunk| &chunk.id == b"EXIF") {
        Some(chunk) => {
            let start = tiff_start(&chunk.payload);
            let mut tiff = chunk.payload[start..].to_vec();
            save_exif::set_orientation(&mut tiff, value)?;
            [&chunk.payload[..start], &tiff].concat()
        }
        None => save_exif::minimal(value),
    };
    set(&mut list, b"EXIF", Some(payload));
    extended(list)
}

pub fn with_metadata_of(encoded: &[u8], original: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let old = file_chunks(original)?;
    let mut list = file_chunks(encoded)?;
    let find = |id: &[u8; 4]| old.iter().find(|chunk| &chunk.id == id).map(|chunk| chunk.payload.to_vec());
    let exif = find(b"EXIF").map(|mut payload| {
        let start = tiff_start(&payload);
        save_exif::fit_to_new_pixels(&mut payload[start..], width, height);
        payload
    });
    let (icc, xmp) = (find(b"ICCP"), find(b"XMP "));
    if exif.is_none() && icc.is_none() && xmp.is_none() {
        return Ok(encoded.to_vec());
    }
    list.retain(|chunk| !matches!(&chunk.id, b"ICCP" | b"EXIF" | b"XMP "));
    add_header(&mut list)?;
    set(&mut list, b"ICCP", icc);
    set(&mut list, b"EXIF", exif);
    set(&mut list, b"XMP ", xmp);
    extended(list)
}
