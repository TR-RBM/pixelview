const ORIENTATION: u16 = 0x0112;
const EXIF_IFD: u16 = 0x8769;
const PIXEL_X_DIMENSION: u16 = 0xA002;
const PIXEL_Y_DIMENSION: u16 = 0xA003;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const ENTRY: usize = 12;

const DAMAGED: &str = "Save not supported: damaged EXIF block";

struct Ifd {
    big: bool,
    offset: usize,
    count: usize,
}

impl Ifd {
    fn entry(&self, index: usize) -> usize {
        self.offset + 2 + index * ENTRY
    }

    fn next_pointer(&self) -> usize {
        self.entry(self.count)
    }

    fn find(&self, tiff: &[u8], tag: u16) -> Option<usize> {
        (0..self.count).map(|index| self.entry(index)).find(|at| read_u16(tiff, *at, self.big) == Some(tag))
    }
}

fn read_u16(data: &[u8], at: usize, big: bool) -> Option<u16> {
    let bytes: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(if big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
}

fn read_u32(data: &[u8], at: usize, big: bool) -> Option<u32> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
}

fn u16_bytes(value: u16, big: bool) -> [u8; 2] {
    if big { value.to_be_bytes() } else { value.to_le_bytes() }
}

fn u32_bytes(value: u32, big: bool) -> [u8; 4] {
    if big { value.to_be_bytes() } else { value.to_le_bytes() }
}

fn byte_order(tiff: &[u8]) -> Option<bool> {
    match tiff.get(..4)? {
        [b'I', b'I', 42, 0] => Some(false),
        [b'M', b'M', 0, 42] => Some(true),
        _ => None,
    }
}

fn ifd_at(tiff: &[u8], big: bool, offset: usize) -> Option<Ifd> {
    let count = usize::from(read_u16(tiff, offset, big)?);
    let ifd = Ifd { big, offset, count };
    (ifd.next_pointer().checked_add(4)? <= tiff.len()).then_some(ifd)
}

fn first_ifd(tiff: &[u8]) -> Option<Ifd> {
    let big = byte_order(tiff)?;
    let offset = read_u32(tiff, 4, big)? as usize;
    ifd_at(tiff, big, offset)
}

fn write_short_entry(tiff: &mut [u8], at: usize, tag: u16, value: u16, big: bool) {
    tiff[at..at + 2].copy_from_slice(&u16_bytes(tag, big));
    tiff[at + 2..at + 4].copy_from_slice(&u16_bytes(SHORT, big));
    tiff[at + 4..at + 8].copy_from_slice(&u32_bytes(1, big));
    tiff[at + 8..at + 10].copy_from_slice(&u16_bytes(value, big));
    tiff[at + 10..at + 12].copy_from_slice(&[0, 0]);
}

#[cfg(test)]
pub fn orientation(tiff: &[u8]) -> Option<u16> {
    let ifd = first_ifd(tiff)?;
    let at = ifd.find(tiff, ORIENTATION)?;
    match read_u16(tiff, at + 2, ifd.big)? {
        LONG => read_u32(tiff, at + 8, ifd.big).and_then(|value| u16::try_from(value).ok()),
        _ => read_u16(tiff, at + 8, ifd.big),
    }
}

pub fn minimal(value: u16) -> Vec<u8> {
    let mut tiff = vec![b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0];
    tiff.extend_from_slice(&[0; ENTRY + 4]);
    write_short_entry(&mut tiff, 10, ORIENTATION, value, false);
    tiff
}

/// Changes the entry in place. If IFD0 has none, appends a copy of IFD0 with the entry and points the
/// header to it, so that no other offset in the block moves (maker notes keep working).
pub fn set_orientation(tiff: &mut Vec<u8>, value: u16) -> Result<(), String> {
    let ifd = first_ifd(tiff).ok_or(DAMAGED)?;
    let big = ifd.big;
    if let Some(at) = ifd.find(tiff, ORIENTATION) {
        write_short_entry(tiff, at, ORIENTATION, value, big);
        return Ok(());
    }
    if tiff.len() % 2 == 1 {
        tiff.push(0);
    }
    let new_offset = u32::try_from(tiff.len()).map_err(|_| DAMAGED)?;
    let count = u16::try_from(ifd.count + 1).map_err(|_| DAMAGED)?;
    let before = (0..ifd.count)
        .take_while(|index| read_u16(tiff, ifd.entry(*index), big).is_some_and(|tag| tag < ORIENTATION))
        .count();
    let entries = tiff[ifd.entry(0)..ifd.entry(ifd.count)].to_vec();
    let next = tiff[ifd.next_pointer()..ifd.next_pointer() + 4].to_vec();
    tiff.extend_from_slice(&u16_bytes(count, big));
    tiff.extend_from_slice(&entries[..before * ENTRY]);
    let at = tiff.len();
    tiff.extend_from_slice(&[0; ENTRY]);
    write_short_entry(tiff, at, ORIENTATION, value, big);
    tiff.extend_from_slice(&entries[before * ENTRY..]);
    tiff.extend_from_slice(&next);
    tiff[4..8].copy_from_slice(&u32_bytes(new_offset, big));
    Ok(())
}

/// For a block that moves to newly written pixels: orientation normal, the thumbnail IFD unlinked
/// (it shows the old pixels), the pixel dimensions updated.
pub fn fit_to_new_pixels(tiff: &mut [u8], width: u32, height: u32) {
    let Some(ifd) = first_ifd(tiff) else { return };
    let big = ifd.big;
    if let Some(at) = ifd.find(tiff, ORIENTATION) {
        write_short_entry(tiff, at, ORIENTATION, 1, big);
    }
    let next = ifd.next_pointer();
    tiff[next..next + 4].copy_from_slice(&[0; 4]);
    let Some(pointer) = ifd.find(tiff, EXIF_IFD) else { return };
    let Some(offset) = read_u32(tiff, pointer + 8, big) else { return };
    let Some(exif) = ifd_at(tiff, big, offset as usize) else { return };
    for (tag, value) in [(PIXEL_X_DIMENSION, width), (PIXEL_Y_DIMENSION, height)] {
        let Some(at) = exif.find(tiff, tag) else { continue };
        match (read_u16(tiff, at + 2, big), read_u32(tiff, at + 4, big)) {
            (Some(LONG), Some(1)) => tiff[at + 8..at + 12].copy_from_slice(&u32_bytes(value, big)),
            (Some(SHORT), Some(1)) => {
                if let Ok(value) = u16::try_from(value) {
                    tiff[at + 8..at + 10].copy_from_slice(&u16_bytes(value, big));
                }
            }
            _ => {}
        }
    }
}
