use std::io::{Read, Seek, SeekFrom};

pub const NOT_AVIF: &str = "Not an AVIF file";
pub const INCOMPLETE: &str = "File is incomplete";
pub const DAMAGED: &str = "File is damaged";

type Kind = [u8; 4];

pub fn read_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        INCOMPLETE.into()
    } else {
        format!("File cannot be read ({error})")
    }
}

fn damaged<T>() -> Result<T, String> {
    Err(DAMAGED.into())
}

/// Reads big-endian fields from a byte slice; a read past its end is the error DAMAGED.
struct Bytes<'a> {
    data: &'a [u8],
}

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        if count > self.data.len() {
            return damaged();
        }
        let (head, rest) = self.data.split_at(count);
        self.data = rest;
        Ok(head)
    }

    fn uint(&mut self, size: usize) -> Result<u64, String> {
        if size > 8 {
            return damaged();
        }
        Ok(self.take(size)?.iter().fold(0, |value, byte| value << 8 | u64::from(*byte)))
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.uint(1)? as u8)
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(self.uint(2)? as u16)
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(self.uint(4)? as u32)
    }

    fn kind(&mut self) -> Result<Kind, String> {
        let bytes = self.take(4)?;
        Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    /// The next box as its type and its body; None at the end of the slice.
    fn next_box(&mut self) -> Result<Option<(Kind, &'a [u8])>, String> {
        if self.data.is_empty() {
            return Ok(None);
        }
        let whole = self.data.len() as u64;
        let mut size = u64::from(self.u32()?);
        let kind = self.kind()?;
        let mut header = 8;
        if size == 1 {
            size = self.uint(8)?;
            header = 16;
        } else if size == 0 {
            size = whole;
        }
        if size < header || size > whole {
            return damaged();
        }
        Ok(Some((kind, self.take((size - header) as usize)?)))
    }
}

fn find_box<'a>(data: &'a [u8], wanted: &Kind) -> Result<Option<&'a [u8]>, String> {
    let mut boxes = Bytes { data };
    while let Some((kind, body)) = boxes.next_box()? {
        if &kind == wanted {
            return Ok(Some(body));
        }
    }
    Ok(None)
}

/// The top-level boxes a reader of the header needs, without the media data.
pub struct Scan {
    pub animation_brand: bool,
    /// The `ftyp` box with its header.
    pub ftyp: Vec<u8>,
    /// The body of the `meta` box.
    pub meta: Option<Vec<u8>>,
    /// The `moov` box with its header.
    pub moov: Option<Vec<u8>>,
    pub moov_header: usize,
}

/// Walks the top-level boxes: reads `ftyp`, `meta` and `moov` and seeks over every other box.
pub fn scan<R: Read + Seek>(file: &mut R, len: u64) -> Result<Scan, String> {
    let mut scan = Scan { animation_brand: false, ftyp: Vec::new(), meta: None, moov: None, moov_header: 0 };
    let mut at = 0u64;
    while at < len {
        let mut header = [0u8; 16];
        if len - at < 8 {
            return Err(if at == 0 { NOT_AVIF } else { INCOMPLETE }.into());
        }
        file.seek(SeekFrom::Start(at)).map_err(read_error)?;
        file.read_exact(&mut header[..8]).map_err(read_error)?;
        let mut size = u64::from(u32::from_be_bytes([header[0], header[1], header[2], header[3]]));
        let kind = [header[4], header[5], header[6], header[7]];
        let mut header_len = 8usize;
        if at == 0 && &kind != b"ftyp" {
            return Err(NOT_AVIF.into());
        }
        if size == 1 {
            if len - at < 16 {
                return Err(INCOMPLETE.into());
            }
            file.read_exact(&mut header[8..]).map_err(read_error)?;
            size = u64::from_be_bytes([
                header[8], header[9], header[10], header[11], header[12], header[13], header[14], header[15],
            ]);
            header_len = 16;
        } else if size == 0 {
            size = len - at;
        }
        if size < header_len as u64 {
            return damaged();
        }
        if size > len - at {
            return Err(INCOMPLETE.into());
        }
        let wanted = match &kind {
            b"ftyp" => at == 0,
            b"meta" => scan.meta.is_none(),
            b"moov" => scan.moov.is_none(),
            _ => false,
        };
        if wanted {
            let mut whole = header[..header_len].to_vec();
            whole.resize(size as usize, 0);
            file.read_exact(&mut whole[header_len..]).map_err(read_error)?;
            match &kind {
                b"ftyp" => {
                    let mut still_brand = false;
                    for (index, brand) in whole[header_len..].chunks_exact(4).enumerate() {
                        if index == 1 {
                            continue;
                        }
                        still_brand |= brand == b"avif";
                        scan.animation_brand |= brand == b"avis";
                    }
                    if !still_brand && !scan.animation_brand {
                        return Err(NOT_AVIF.into());
                    }
                    scan.ftyp = whole;
                }
                b"meta" => scan.meta = Some(whole.split_off(header_len)),
                _ => {
                    scan.moov = Some(whole);
                    scan.moov_header = header_len;
                }
            }
        }
        at += size;
    }
    if scan.ftyp.is_empty() {
        return Err(NOT_AVIF.into());
    }
    Ok(scan)
}

/// Where the first extent of an item lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    File { offset: u64, length: u64 },
    Idat { offset: u64, length: u64 },
}

/// What the `meta` box says about the primary item.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub size: Option<(u32, u32)>,
    /// `irot`: quarter turns anti-clockwise.
    pub turns: Option<u8>,
    /// `imir`: 0 exchanges top and bottom, 1 exchanges left and right.
    pub mirror: Option<u8>,
    /// End of the last byte of the primary item in the file, if it lies in the file.
    pub data_end: u64,
    pub exif: Option<Place>,
}

struct Location {
    id: u32,
    place: Option<Place>,
    end: u64,
}

fn read_iloc(body: &[u8]) -> Result<Vec<Location>, String> {
    let mut bytes = Bytes { data: body };
    let version = bytes.u8()?;
    bytes.take(3)?;
    let sizes = bytes.u8()?;
    let (offset_size, length_size) = (usize::from(sizes >> 4), usize::from(sizes & 15));
    let sizes = bytes.u8()?;
    let base_size = usize::from(sizes >> 4);
    let index_size = if version == 1 || version == 2 { usize::from(sizes & 15) } else { 0 };
    let count = if version < 2 { u32::from(bytes.u16()?) } else { bytes.u32()? };
    let mut items = Vec::new();
    for _ in 0..count {
        let id = if version < 2 { u32::from(bytes.u16()?) } else { bytes.u32()? };
        let method = if version == 1 || version == 2 { bytes.u16()? & 15 } else { 0 };
        bytes.u16()?;
        let base = bytes.uint(base_size)?;
        let extents = bytes.u16()?;
        let mut place = None;
        let mut end = 0u64;
        for extent in 0..extents {
            bytes.uint(index_size)?;
            let offset = base.checked_add(bytes.uint(offset_size)?).ok_or(DAMAGED)?;
            let length = bytes.uint(length_size)?;
            if method == 0 {
                end = end.max(offset.checked_add(length).ok_or(DAMAGED)?);
            }
            if extent == 0 {
                place = match method {
                    0 => Some(Place::File { offset, length }),
                    1 => Some(Place::Idat { offset, length }),
                    _ => None,
                };
            }
        }
        items.push(Location { id, place, end });
    }
    Ok(items)
}

/// The ids of the items of type `Exif`.
fn read_iinf(body: &[u8]) -> Result<Vec<u32>, String> {
    let mut bytes = Bytes { data: body };
    let version = bytes.u8()?;
    bytes.take(3)?;
    if version == 0 {
        bytes.u16()?;
    } else {
        bytes.u32()?;
    }
    let mut found = Vec::new();
    while let Some((kind, entry)) = bytes.next_box()? {
        if &kind != b"infe" {
            continue;
        }
        let mut entry = Bytes { data: entry };
        let version = entry.u8()?;
        entry.take(3)?;
        if version < 2 {
            continue;
        }
        let id = if version == 2 { u32::from(entry.u16()?) } else { entry.u32()? };
        entry.u16()?;
        if &entry.kind()? == b"Exif" {
            found.push(id);
        }
    }
    Ok(found)
}

/// The ids of the items that describe item `target` (reference type `cdsc`).
fn read_iref(body: &[u8], target: u32) -> Result<Vec<u32>, String> {
    let mut bytes = Bytes { data: body };
    let version = bytes.u8()?;
    bytes.take(3)?;
    let id_size = if version == 0 { 2 } else { 4 };
    let mut found = Vec::new();
    while let Some((kind, entry)) = bytes.next_box()? {
        let mut entry = Bytes { data: entry };
        let from = entry.uint(id_size)? as u32;
        let count = entry.u16()?;
        for _ in 0..count {
            if entry.uint(id_size)? as u32 == target && &kind == b"cdsc" {
                found.push(from);
            }
        }
    }
    Ok(found)
}

/// The indexes (from 1) into `ipco` of the properties of item `target`, in their order.
fn read_ipma(body: &[u8], target: u32) -> Result<Vec<usize>, String> {
    let mut bytes = Bytes { data: body };
    let version = bytes.u8()?;
    bytes.take(2)?;
    let wide = bytes.u8()? & 1 == 1;
    let entries = bytes.u32()?;
    let mut found = Vec::new();
    for _ in 0..entries {
        let id = if version < 1 { u32::from(bytes.u16()?) } else { bytes.u32()? };
        let count = bytes.u8()?;
        for _ in 0..count {
            let index = if wide { usize::from(bytes.u16()? & 0x7fff) } else { usize::from(bytes.u8()? & 0x7f) };
            if id == target {
                found.push(index);
            }
        }
    }
    Ok(found)
}

/// Sets the rotation and the mirror from the `irot` and `imir` boxes among `boxes`.
fn read_transforms<'a>(
    boxes: impl Iterator<Item = (Kind, &'a [u8])>,
    turns: &mut Option<u8>,
    mirror: &mut Option<u8>,
) -> Result<(), String> {
    for (kind, body) in boxes {
        match &kind {
            b"irot" => *turns = Some(Bytes { data: body }.u8()? & 3),
            b"imir" => *mirror = Some(Bytes { data: body }.u8()? & 1),
            _ => {}
        }
    }
    Ok(())
}

pub fn read_meta(meta: &[u8]) -> Result<Item, String> {
    let mut item = Item::default();
    let body = meta.get(4..).ok_or(DAMAGED)?;
    let Some(pitm) = find_box(body, b"pitm")? else {
        return Ok(item);
    };
    let mut pitm = Bytes { data: pitm };
    let version = pitm.u8()?;
    pitm.take(3)?;
    let primary = if version == 0 { u32::from(pitm.u16()?) } else { pitm.u32()? };

    if let Some(iprp) = find_box(body, b"iprp")? {
        let mut properties = Vec::new();
        if let Some(ipco) = find_box(iprp, b"ipco")? {
            let mut boxes = Bytes { data: ipco };
            while let Some(property) = boxes.next_box()? {
                properties.push(property);
            }
        }
        let mut owned = Vec::new();
        let mut boxes = Bytes { data: iprp };
        while let Some((kind, ipma)) = boxes.next_box()? {
            if &kind == b"ipma" {
                owned.extend(read_ipma(ipma, primary)?);
            }
        }
        let owned: Vec<(Kind, &[u8])> =
            owned.iter().filter_map(|index| properties.get(index.wrapping_sub(1)).copied()).collect();
        for (kind, property) in &owned {
            if kind == b"ispe" {
                let mut ispe = Bytes { data: property };
                ispe.take(4)?;
                item.size = Some((ispe.u32()?, ispe.u32()?));
            }
        }
        read_transforms(owned.into_iter(), &mut item.turns, &mut item.mirror)?;
    }

    let locations = match find_box(body, b"iloc")? {
        Some(iloc) => read_iloc(iloc)?,
        None => Vec::new(),
    };
    if let Some(location) = locations.iter().find(|location| location.id == primary) {
        item.data_end = location.end;
    }
    let exif_items = match find_box(body, b"iinf")? {
        Some(iinf) => read_iinf(iinf)?,
        None => Vec::new(),
    };
    if !exif_items.is_empty() {
        let describing = match find_box(body, b"iref")? {
            Some(iref) => read_iref(iref, primary)?,
            None => Vec::new(),
        };
        item.exif = locations
            .iter()
            .find(|location| exif_items.contains(&location.id) && describing.contains(&location.id))
            .and_then(|location| location.place);
    }
    Ok(item)
}

/// What the `moov` box says about the colour track of an image sequence.
#[derive(Debug, PartialEq, Eq)]
pub struct Sequence {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub turns: Option<u8>,
    pub mirror: Option<u8>,
}

const VISUAL_SAMPLE_ENTRY: usize = 78;

fn read_track(trak: &[u8]) -> Result<Option<Sequence>, String> {
    let Some(mdia) = find_box(trak, b"mdia")? else {
        return Ok(None);
    };
    let Some(hdlr) = find_box(mdia, b"hdlr")? else {
        return Ok(None);
    };
    let mut hdlr = Bytes { data: hdlr };
    hdlr.take(8)?;
    let handler = hdlr.kind()?;
    if &handler != b"pict" && &handler != b"vide" {
        return Ok(None);
    }
    let Some(minf) = find_box(mdia, b"minf")? else {
        return Ok(None);
    };
    let Some(stbl) = find_box(minf, b"stbl")? else {
        return Ok(None);
    };
    let Some(stsd) = find_box(stbl, b"stsd")? else {
        return Ok(None);
    };
    let mut stsd = Bytes { data: stsd };
    stsd.take(8)?;
    let Some((format, entry)) = stsd.next_box()? else {
        return Ok(None);
    };
    if &format != b"av01" {
        return Ok(None);
    }
    let mut entry = Bytes { data: entry };
    let mut fixed = Bytes { data: entry.take(VISUAL_SAMPLE_ENTRY)? };
    fixed.take(24)?;
    let (width, height) = (u32::from(fixed.u16()?), u32::from(fixed.u16()?));
    let mut children = Vec::new();
    while let Some(child) = entry.next_box()? {
        children.push(child);
    }
    let (mut turns, mut mirror) = (None, None);
    read_transforms(children.into_iter(), &mut turns, &mut mirror)?;

    let frames = if let Some(stsz) = find_box(stbl, b"stsz")? {
        let mut stsz = Bytes { data: stsz };
        stsz.take(8)?;
        stsz.u32()?
    } else if let Some(stz2) = find_box(stbl, b"stz2")? {
        let mut stz2 = Bytes { data: stz2 };
        stz2.take(8)?;
        stz2.u32()?
    } else {
        0
    };
    Ok(Some(Sequence { width, height, frames, turns, mirror }))
}

/// The first AV1 picture track of the `moov` box, given with its header.
pub fn read_moov(moov: &[u8], header: usize) -> Result<Option<Sequence>, String> {
    let mut boxes = Bytes { data: moov.get(header..).ok_or(DAMAGED)? };
    while let Some((kind, trak)) = boxes.next_box()? {
        if &kind == b"trak" {
            if let Some(sequence) = read_track(trak)? {
                return Ok(Some(sequence));
            }
        }
    }
    Ok(None)
}

const TAG_ORIENTATION: u16 = 0x0112;
const TYPE_SHORT: u16 = 3;

/// Reads `count` bytes at `offset` of an item's first extent; None if they lie outside of it.
fn read_place<R: Read + Seek>(
    file: &mut R,
    len: u64,
    meta: &[u8],
    place: Place,
    offset: u64,
    count: usize,
) -> Result<Option<Vec<u8>>, String> {
    let (start, length) = match place {
        Place::File { offset, length } | Place::Idat { offset, length } => (offset, length),
    };
    let Some(end) = offset.checked_add(count as u64) else {
        return Ok(None);
    };
    if end > length {
        return Ok(None);
    }
    let Some(at) = start.checked_add(offset) else {
        return Ok(None);
    };
    match place {
        Place::File { .. } => {
            if at.checked_add(count as u64).is_none_or(|end| end > len) {
                return Ok(None);
            }
            let mut bytes = vec![0u8; count];
            file.seek(SeekFrom::Start(at)).map_err(read_error)?;
            file.read_exact(&mut bytes).map_err(read_error)?;
            Ok(Some(bytes))
        }
        Place::Idat { .. } => {
            let idat = match meta.get(4..) {
                Some(body) => find_box(body, b"idat")?,
                None => None,
            };
            let from = usize::try_from(at).ok();
            let bytes = idat.zip(from).and_then(|(idat, from)| idat.get(from..from.checked_add(count)?));
            Ok(bytes.map(<[u8]>::to_vec))
        }
    }
}

/// The value of the orientation tag (1 to 8) in the first directory of an Exif item.
pub fn exif_orientation<R: Read + Seek>(
    file: &mut R,
    len: u64,
    meta: &[u8],
    place: Place,
) -> Result<Option<u16>, String> {
    let Some(prefix) = read_place(file, len, meta, place, 0, 4)? else {
        return Ok(None);
    };
    let tiff = 4 + u64::from(u32::from_be_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]));
    let Some(header) = read_place(file, len, meta, place, tiff, 8)? else {
        return Ok(None);
    };
    let little = match &header[..4] {
        b"II\x2a\x00" => true,
        b"MM\x00\x2a" => false,
        _ => return Ok(None),
    };
    let short = |bytes: &[u8]| {
        let pair = [bytes[0], bytes[1]];
        if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) }
    };
    let quad = [header[4], header[5], header[6], header[7]];
    let directory = tiff + u64::from(if little { u32::from_le_bytes(quad) } else { u32::from_be_bytes(quad) });
    let Some(count) = read_place(file, len, meta, place, directory, 2)? else {
        return Ok(None);
    };
    let Some(entries) = read_place(file, len, meta, place, directory + 2, usize::from(short(&count)) * 12)? else {
        return Ok(None);
    };
    for entry in entries.chunks_exact(12) {
        if short(&entry[0..2]) == TAG_ORIENTATION && short(&entry[2..4]) == TYPE_SHORT {
            let value = short(&entry[8..10]);
            return Ok((1..=8).contains(&value).then_some(value));
        }
    }
    Ok(None)
}
