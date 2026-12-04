const DAMAGED: &str = "Save failed: damaged TIFF file";
const ENTRY: usize = 12;
const X_RESOLUTION: u16 = 282;
const Y_RESOLUTION: u16 = 283;
const EXIF_IFD: u16 = 34665;
const GPS_IFD: u16 = 34853;
const INTEROPERABILITY_IFD: u16 = 40965;
/// The EXIF directory lies in the first directory, the interoperability directory in the EXIF directory.
const SUB_DIRECTORIES: u8 = 2;

/// The tags of the first directory that describe the picture and not the layout of its pixel data: description,
/// maker, model, resolution, software, date, artist, host, copyright, XMP, IPTC, Photoshop, EXIF and GPS.
const KEPT: [u16; 16] =
    [270, 271, 272, X_RESOLUTION, Y_RESOLUTION, 296, 305, 306, 315, 316, 700, 33432, 33723, 34377, EXIF_IFD, GPS_IFD];

struct Tiff<'a> {
    data: &'a [u8],
    big: bool,
}

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    value: [u8; 4],
}

fn unit(kind: u16) -> Option<(usize, usize)> {
    match kind {
        1 | 2 | 6 | 7 => Some((1, 1)),
        3 | 8 => Some((2, 2)),
        4 | 9 | 11 | 13 => Some((4, 4)),
        5 | 10 => Some((8, 4)),
        12 => Some((8, 8)),
        _ => None,
    }
}

fn number(bytes: &[u8], big: bool) -> u32 {
    let fold = |value: u32, byte: &u8| value << 8 | u32::from(*byte);
    if big { bytes.iter().fold(0, fold) } else { bytes.iter().rev().fold(0, fold) }
}

fn push(out: &mut Vec<u8>, value: u32, size: usize, big: bool) {
    let bytes = value.to_be_bytes();
    if big {
        out.extend_from_slice(&bytes[4 - size..]);
    } else {
        out.extend(bytes[4 - size..].iter().rev());
    }
}

impl<'a> Tiff<'a> {
    fn open(data: &'a [u8]) -> Option<Tiff<'a>> {
        match data.get(..4)? {
            [b'I', b'I', 42, 0] => Some(Tiff { data, big: false }),
            [b'M', b'M', 0, 42] => Some(Tiff { data, big: true }),
            _ => None,
        }
    }

    fn directory(&self, offset: usize) -> Option<(Vec<Entry>, u32)> {
        let count = number(self.data.get(offset..offset + 2)?, self.big) as usize;
        let raw = self.data.get(offset + 2..offset + 2 + count * ENTRY + 4)?;
        let entries = raw[..count * ENTRY].chunks_exact(ENTRY).map(|entry| Entry {
            tag: number(&entry[..2], self.big) as u16,
            kind: number(&entry[2..4], self.big) as u16,
            count: number(&entry[4..8], self.big),
            value: [entry[8], entry[9], entry[10], entry[11]],
        });
        Some((entries.collect(), number(&raw[count * ENTRY..], self.big)))
    }

    fn first(&self) -> Option<(Vec<Entry>, u32)> {
        self.directory(number(self.data.get(4..8)?, self.big) as usize)
    }

    fn value(&self, entry: &Entry) -> Option<Vec<u8>> {
        let size = unit(entry.kind)?.0.checked_mul(entry.count as usize)?;
        if size <= 4 {
            return Some(entry.value[..size].to_vec());
        }
        let offset = number(&entry.value, self.big) as usize;
        Some(self.data.get(offset..offset.checked_add(size)?)?.to_vec())
    }
}

pub fn check(file: &[u8]) -> Result<(), String> {
    if matches!(file.get(..4), Some([b'I', b'I', 43, 0] | [b'M', b'M', 0, 43])) {
        return Err("Save not supported: BigTIFF".into());
    }
    let (_, next) = Tiff::open(file).and_then(|tiff| tiff.first()).ok_or(DAMAGED)?;
    if next != 0 {
        return Err("Save not supported: multi-page TIFF".into());
    }
    Ok(())
}

struct Writer {
    data: Vec<u8>,
    big: bool,
}

impl Writer {
    fn place(&mut self) -> u32 {
        if self.data.len() % 2 == 1 {
            self.data.push(0);
        }
        self.data.len() as u32
    }

    /// Copies the entry with its value into this file, in the byte order of this file.
    fn copy(&mut self, old: &Tiff, entry: &Entry, depth: u8) -> Option<Entry> {
        if matches!(entry.tag, EXIF_IFD | GPS_IFD | INTEROPERABILITY_IFD) {
            if depth == SUB_DIRECTORIES {
                return None;
            }
            let (entries, _) = old.directory(number(&entry.value, old.big) as usize)?;
            let copies: Vec<Entry> = entries.iter().filter_map(|entry| self.copy(old, entry, depth + 1)).collect();
            let offset = self.directory(&copies);
            let mut value = Vec::new();
            push(&mut value, offset, 4, self.big);
            return Some(Entry { tag: entry.tag, kind: 4, count: 1, value: value.try_into().ok()? });
        }
        let (_, step) = unit(entry.kind)?;
        let mut bytes = old.value(entry)?;
        if old.big != self.big {
            bytes.chunks_exact_mut(step).for_each(|sample| sample.reverse());
        }
        let mut value = [0; 4];
        if bytes.len() <= 4 {
            value[..bytes.len()].copy_from_slice(&bytes);
        } else {
            let mut offset = Vec::new();
            push(&mut offset, self.place(), 4, self.big);
            value.copy_from_slice(&offset);
            self.data.extend_from_slice(&bytes);
        }
        Some(Entry { tag: entry.tag, kind: entry.kind, count: entry.count, value })
    }

    fn directory(&mut self, entries: &[Entry]) -> u32 {
        let offset = self.place();
        push(&mut self.data, entries.len() as u32, 2, self.big);
        for entry in entries {
            push(&mut self.data, u32::from(entry.tag), 2, self.big);
            push(&mut self.data, u32::from(entry.kind), 2, self.big);
            push(&mut self.data, entry.count, 4, self.big);
            self.data.extend_from_slice(&entry.value);
        }
        self.data.extend_from_slice(&[0; 4]);
        offset
    }
}

/// Appends a new first directory to the encoded file: its own entries and the kept entries of the original with
/// their values. With a transposition the resolutions of the two axes change places.
pub fn with_metadata_of(encoded: Vec<u8>, original: &[u8], transposed: bool) -> Result<Vec<u8>, String> {
    let old = Tiff::open(original).ok_or(DAMAGED)?;
    let (old_entries, _) = old.first().ok_or(DAMAGED)?;
    let (mut entries, big) = {
        let new = Tiff::open(&encoded).ok_or(DAMAGED)?;
        (new.first().ok_or(DAMAGED)?.0, new.big)
    };
    let mut writer = Writer { data: encoded, big };
    let mut copied = false;
    for entry in old_entries.iter().filter(|entry| KEPT.contains(&entry.tag)) {
        let Some(mut copy) = writer.copy(&old, entry, 0) else { continue };
        copy.tag = match copy.tag {
            X_RESOLUTION if transposed => Y_RESOLUTION,
            Y_RESOLUTION if transposed => X_RESOLUTION,
            tag => tag,
        };
        entries.retain(|own| own.tag != copy.tag);
        entries.push(copy);
        copied = true;
    }
    if !copied {
        return Ok(writer.data);
    }
    entries.sort_by_key(|entry| entry.tag);
    let offset = writer.directory(&entries);
    let mut pointer = Vec::new();
    push(&mut pointer, offset, 4, writer.big);
    writer.data[4..8].copy_from_slice(&pointer);
    Ok(writer.data)
}
