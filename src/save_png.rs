use crate::save_exif;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const DAMAGED: &str = "Save failed: damaged PNG file";

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
    raw: &'a [u8],
}

fn chunks(file: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    if !file.starts_with(SIGNATURE) {
        return Err(DAMAGED.into());
    }
    let mut list = Vec::new();
    let mut at = SIGNATURE.len();
    while at < file.len() {
        let head = file.get(at..at + 8).ok_or(DAMAGED)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let end = at + 12 + length;
        let raw = file.get(at..end).ok_or(DAMAGED)?;
        list.push(Chunk { kind: [head[4], head[5], head[6], head[7]], data: &raw[8..8 + length], raw });
        at = end;
    }
    Ok(list)
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = u32::MAX;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

fn is_critical(kind: &[u8; 4]) -> bool {
    kind[0].is_ascii_uppercase()
}

/// Copies what stays true for the new pixels: the colour space chunks, the pixel size with the axes swapped on
/// a transposition, EXIF fitted to the new pixels and every chunk the PNG standard marks as safe to copy (text).
fn push_kept(out: &mut Vec<u8>, chunk: &Chunk, width: u32, height: u32, transposed: bool) {
    match &chunk.kind {
        b"eXIf" => {
            let mut tiff = chunk.data.to_vec();
            save_exif::fit_to_new_pixels(&mut tiff, width, height);
            push_chunk(out, &chunk.kind, &tiff);
        }
        b"pHYs" if transposed && chunk.data.len() == 9 => {
            let mut data = chunk.data.to_vec();
            let (x, y) = data[..8].split_at_mut(4);
            x.swap_with_slice(y);
            push_chunk(out, &chunk.kind, &data);
        }
        b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"cICP" | b"mDCV" | b"cLLI" => out.extend_from_slice(chunk.raw),
        kind if !is_critical(kind) && kind[3].is_ascii_lowercase() => out.extend_from_slice(chunk.raw),
        _ => {}
    }
}

pub fn with_metadata_of(
    encoded: &[u8],
    original: &[u8],
    width: u32,
    height: u32,
    transposed: bool,
) -> Result<Vec<u8>, String> {
    let old = chunks(original)?;
    let new = chunks(encoded)?;
    let first_data = old.iter().position(|chunk| &chunk.kind == b"IDAT").ok_or(DAMAGED)?;
    let last_data = old.iter().rposition(|chunk| &chunk.kind == b"IDAT").ok_or(DAMAGED)?;
    let mut out = SIGNATURE.to_vec();
    for chunk in new.iter().filter(|chunk| is_critical(&chunk.kind)) {
        if &chunk.kind == b"IEND" {
            for kept in &old[last_data..] {
                push_kept(&mut out, kept, width, height, transposed);
            }
        }
        out.extend_from_slice(chunk.raw);
        if &chunk.kind == b"IHDR" {
            for kept in &old[..first_data] {
                push_kept(&mut out, kept, width, height, transposed);
            }
        }
    }
    Ok(out)
}
