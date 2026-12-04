const EXTENSION: u8 = 0x21;
const APPLICATION: u8 = 0xFF;
const IMAGE: u8 = 0x2C;

fn color_table(packed: u8) -> usize {
    if packed & 0x80 == 0 { 0 } else { 3 << ((packed & 7) + 1) }
}

fn skip_blocks(data: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let size = usize::from(*data.get(at)?);
        at += 1 + size;
        if size == 0 {
            return Some(at);
        }
    }
}

/// The raw loop count of the Netscape extension (0 = endless), or None for a file without it. The image crate
/// reports both as endless, and a file without the extension must stay without it.
pub fn loop_count(data: &[u8]) -> Option<u16> {
    let mut at = 13 + color_table(*data.get(10)?);
    loop {
        match *data.get(at)? {
            EXTENSION => {
                if *data.get(at + 1)? == APPLICATION && matches!(data.get(at + 3..at + 14)?, b"NETSCAPE2.0" | b"ANIMEXTS1.0") {
                    let block = data.get(at + 14..at + 18)?;
                    if block[0] >= 3 && block[1] == 1 {
                        return Some(u16::from_le_bytes([block[2], block[3]]));
                    }
                }
                at = skip_blocks(data, at + 2)?;
            }
            IMAGE => {
                at += 10 + color_table(*data.get(at + 9)?);
                at = skip_blocks(data, at + 1)?;
            }
            _ => return None,
        }
    }
}
