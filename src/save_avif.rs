use crate::orient::Orient;
use crate::save_exif;

const DAMAGED: &str = "Save failed: damaged AVIF file";
const XMP_TYPE: &[u8] = b"application/rdf+xml\0";
/// Colour primaries 2 and transfer characteristics 2 of a colr box: both unspecified.
const UNSPECIFIED: &[u8] = &[0, 2, 0, 2];
/// Matrix coefficients 6 (BT.601) and the full range flag: how the AVIF encoder of the image crate stores pixels.
const ENCODED_AS: [u8; 3] = [0, 6, 0x80];

type Kind = [u8; 4];

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, at: 0 }
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8], String> {
        let slice = self.data.get(self.at..self.at.checked_add(count).ok_or(DAMAGED)?).ok_or(DAMAGED)?;
        self.at += count;
        Ok(slice)
    }

    fn sized(&mut self, count: usize) -> Result<u64, String> {
        Ok(self.bytes(count)?.iter().fold(0, |value, byte| value << 8 | u64::from(*byte)))
    }

    fn rest(&self) -> &'a [u8] {
        &self.data[self.at..]
    }
}

fn push_sized(out: &mut Vec<u8>, value: u64, count: usize) {
    out.extend_from_slice(&value.to_be_bytes()[8 - count..]);
}

struct Boxed<'a> {
    kind: Kind,
    start: usize,
    body: &'a [u8],
    raw: &'a [u8],
}

fn boxes(data: &[u8]) -> Result<Vec<Boxed<'_>>, String> {
    let mut list = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let mut reader = Reader::new(&data[at..]);
        let mut size = reader.sized(4)?;
        let kind: Kind = reader.bytes(4)?.try_into().map_err(|_| DAMAGED)?;
        if size == 1 {
            size = reader.sized(8)?;
        } else if size == 0 {
            size = (data.len() - at) as u64;
        }
        let end = usize::try_from(size).ok().and_then(|size| at.checked_add(size)).ok_or(DAMAGED)?;
        let raw = data.get(at..end).ok_or(DAMAGED)?;
        let body = raw.get(reader.at..).ok_or(DAMAGED)?;
        list.push(Boxed { kind, start: at, body, raw });
        at = end;
    }
    Ok(list)
}

fn boxed(kind: &Kind, parts: &[&[u8]]) -> Result<Vec<u8>, String> {
    let size: usize = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut out = u32::try_from(size).map_err(|_| "Save not supported: AVIF box above 4 GB")?.to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    for part in parts {
        out.extend_from_slice(part);
    }
    Ok(out)
}

struct Item {
    id: u32,
    kind: Kind,
    content_type: Vec<u8>,
}

struct Extent {
    index: u64,
    offset: u64,
    length: u64,
}

/// Where the bytes of an item are. `offset` is absolute (the base offset of the box is added on reading); for an
/// appended item it counts from the start of the bytes that `write` appends.
struct Location {
    id: u32,
    method: u16,
    data_reference: u16,
    extents: Vec<Extent>,
    appended: bool,
}

struct Association {
    item: u32,
    properties: Vec<(bool, u16)>,
}

struct Avif<'a> {
    file: &'a [u8],
    meta_start: usize,
    meta_end: usize,
    meta_flags: &'a [u8],
    sequence: Option<std::ops::Range<usize>>,
    new_sequence: Option<Vec<u8>>,
    children: Vec<(Kind, Vec<u8>)>,
    primary: u32,
    info_flags: Vec<u8>,
    infos: Vec<Vec<u8>>,
    items: Vec<Item>,
    location_version: u8,
    index_size: usize,
    locations: Vec<Location>,
    references: Option<Vec<u8>>,
    properties: Vec<Vec<u8>>,
    associations: Vec<Association>,
    structure_changed: bool,
    infos_changed: bool,
    properties_changed: bool,
    tail: Vec<u8>,
    patches: Vec<(usize, Vec<u8>)>,
}

fn full_box(body: &[u8]) -> Result<(u8, &[u8], &[u8]), String> {
    if body.len() < 4 {
        return Err(DAMAGED.into());
    }
    Ok((body[0], &body[..4], &body[4..]))
}

fn parse_item(raw: &[u8]) -> Result<Item, String> {
    let entry = boxes(raw)?.into_iter().next().ok_or(DAMAGED)?;
    let (version, _, rest) = full_box(entry.body)?;
    let mut reader = Reader::new(rest);
    let id = reader.sized(if version >= 3 { 4 } else { 2 })? as u32;
    reader.sized(2)?;
    if version < 2 {
        return Ok(Item { id, kind: [0; 4], content_type: Vec::new() });
    }
    let kind: Kind = reader.bytes(4)?.try_into().map_err(|_| DAMAGED)?;
    let mut strings = reader.rest().split_inclusive(|byte| *byte == 0);
    strings.next();
    let content_type = if &kind == b"mime" { strings.next().unwrap_or(&[]).to_vec() } else { Vec::new() };
    Ok(Item { id, kind, content_type })
}

fn parse_locations(body: &[u8]) -> Result<(u8, usize, Vec<Location>), String> {
    let (version, _, rest) = full_box(body)?;
    let mut reader = Reader::new(rest);
    let sizes = reader.sized(2)?;
    let (offset_size, length_size) = ((sizes >> 12) as usize, (sizes >> 8 & 15) as usize);
    let (base_size, index_size) = ((sizes >> 4 & 15) as usize, if version > 0 { (sizes & 15) as usize } else { 0 });
    let count = reader.sized(if version < 2 { 2 } else { 4 })?;
    let mut locations = Vec::new();
    for _ in 0..count {
        let id = reader.sized(if version < 2 { 2 } else { 4 })? as u32;
        let method = if version > 0 { reader.sized(2)? as u16 & 15 } else { 0 };
        let data_reference = reader.sized(2)? as u16;
        let base = reader.sized(base_size)?;
        let mut extents = Vec::new();
        for _ in 0..reader.sized(2)? {
            let index = reader.sized(index_size)?;
            let offset = base.checked_add(reader.sized(offset_size)?).ok_or(DAMAGED)?;
            extents.push(Extent { index, offset, length: reader.sized(length_size)? });
        }
        locations.push(Location { id, method, data_reference, extents, appended: false });
    }
    Ok((version, index_size, locations))
}

fn parse_associations(body: &[u8], associations: &mut Vec<Association>) -> Result<(), String> {
    let (version, flags, rest) = full_box(body)?;
    let wide = flags[3] & 1 == 1;
    let mut reader = Reader::new(rest);
    for _ in 0..reader.sized(4)? {
        let item = reader.sized(if version < 1 { 2 } else { 4 })? as u32;
        let mut properties = Vec::new();
        for _ in 0..reader.sized(1)? {
            let value = reader.sized(if wide { 2 } else { 1 })? as u16;
            let essential = if wide { 0x8000 } else { 0x80 };
            properties.push((value & essential != 0, value & (essential - 1)));
        }
        associations.push(Association { item, properties });
    }
    Ok(())
}

fn kind_of(raw: &[u8]) -> &[u8] {
    raw.get(4..8).unwrap_or(&[])
}

fn is_transform(raw: &[u8]) -> bool {
    matches!(kind_of(raw), b"irot" | b"imir")
}

impl<'a> Avif<'a> {
    fn parse(file: &'a [u8]) -> Result<Avif<'a>, String> {
        let top = boxes(file)?;
        let meta = top.iter().find(|entry| &entry.kind == b"meta").ok_or("Save not supported: AVIF without meta box")?;
        let (_, meta_flags, rest) = full_box(meta.body)?;
        let mut avif = Avif {
            file,
            meta_start: meta.start,
            meta_end: meta.start + meta.raw.len(),
            meta_flags,
            sequence: top.iter().find(|entry| &entry.kind == b"moov").map(|entry| entry.start..entry.start + entry.raw.len()),
            new_sequence: None,
            children: Vec::new(),
            primary: 0,
            info_flags: Vec::new(),
            infos: Vec::new(),
            items: Vec::new(),
            location_version: 0,
            index_size: 0,
            locations: Vec::new(),
            references: None,
            properties: Vec::new(),
            associations: Vec::new(),
            structure_changed: false,
            infos_changed: false,
            properties_changed: false,
            tail: Vec::new(),
            patches: Vec::new(),
        };
        for child in boxes(rest)? {
            match &child.kind {
                b"pitm" => {
                    let (version, _, rest) = full_box(child.body)?;
                    avif.primary = Reader::new(rest).sized(if version == 0 { 2 } else { 4 })? as u32;
                }
                b"iinf" => {
                    let (version, flags, rest) = full_box(child.body)?;
                    avif.info_flags = flags.to_vec();
                    for entry in boxes(rest.get(if version == 0 { 2 } else { 4 }..).ok_or(DAMAGED)?)? {
                        avif.items.push(parse_item(entry.raw)?);
                        avif.infos.push(entry.raw.to_vec());
                    }
                }
                b"iloc" => (avif.location_version, avif.index_size, avif.locations) = parse_locations(child.body)?,
                b"iref" => avif.references = Some(child.body.to_vec()),
                b"iprp" => {
                    for part in boxes(child.body)? {
                        match &part.kind {
                            b"ipco" => avif.properties = boxes(part.body)?.iter().map(|entry| entry.raw.to_vec()).collect(),
                            b"ipma" => parse_associations(part.body, &mut avif.associations)?,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            avif.children.push((child.kind, child.raw.to_vec()));
        }
        let complete = ["pitm", "iinf", "iloc", "iprp"].iter().all(|kind| avif.child(kind.as_bytes()).is_some());
        let inside = avif.locations.iter().filter(|location| location.method == 0 && location.data_reference == 0).any(
            |location| location.extents.iter().any(|extent| (avif.meta_start as u64..avif.meta_end as u64).contains(&extent.offset)),
        );
        if !complete || inside {
            return Err("Save not supported: AVIF file structure".into());
        }
        Ok(avif)
    }

    fn child(&self, kind: &[u8]) -> Option<&Vec<u8>> {
        self.children.iter().find(|(child, _)| child == kind).map(|(_, raw)| raw)
    }

    /// The place of an item in the file, if it is one run of bytes there.
    fn range(&self, id: u32) -> Option<std::ops::Range<usize>> {
        let location = self.locations.iter().find(|location| location.id == id)?;
        let [extent] = location.extents.as_slice() else { return None };
        if location.method != 0 || location.data_reference != 0 || location.appended {
            return None;
        }
        let start = usize::try_from(extent.offset).ok()?;
        let end = start.checked_add(usize::try_from(extent.length).ok()?)?;
        (end <= self.file.len() && extent.length > 0).then_some(start..end)
    }

    fn item(&self, kind: &Kind, content_type: &[u8]) -> Option<u32> {
        self.items.iter().find(|item| &item.kind == kind && item.content_type == content_type).map(|item| item.id)
    }

    /// The range of the TIFF block of the Exif item in the file.
    fn exif_range(&self) -> Option<std::ops::Range<usize>> {
        let range = self.range(self.item(b"Exif", b"")?)?;
        let skip = u32::from_be_bytes(self.file.get(range.start..range.start + 4)?.try_into().ok()?) as usize;
        let start = range.start.checked_add(4)?.checked_add(skip)?;
        (start < range.end).then_some(start..range.end)
    }

    fn exif(&self) -> Option<Vec<u8>> {
        Some(self.file[self.exif_range()?].to_vec())
    }

    fn primary_properties(&self) -> impl Iterator<Item = (usize, &[u8])> {
        let list = self.associations.iter().find(|association| association.item == self.primary);
        list.into_iter().flat_map(|association| association.properties.iter()).filter_map(|(_, index)| {
            let at = usize::from(*index).checked_sub(1)?;
            Some((at, self.properties.get(at)?.as_slice()))
        })
    }

    /// Puts the bytes of a new or an existing item into a new mdat box at the end of the file. A new item is tied to
    /// the primary item as its description (cdsc).
    fn set_item(&mut self, kind: &Kind, name: &[u8], content_type: &[u8], payload: &[u8]) -> Result<(), String> {
        let offset = self.tail.len() as u64;
        self.tail.extend_from_slice(payload);
        let extents = vec![Extent { index: 0, offset, length: payload.len() as u64 }];
        self.structure_changed = true;
        if let Some(id) = self.item(kind, content_type) {
            let location = self.locations.iter_mut().find(|location| location.id == id).ok_or(DAMAGED)?;
            (location.method, location.data_reference, location.extents, location.appended) = (0, 0, extents, true);
            return Ok(());
        }
        let id = self.items.iter().map(|item| item.id).max().unwrap_or(0) + 1;
        let (id_bytes, version) = (id.to_be_bytes(), if id > 0xFFFF { 3 } else { 2 });
        let id_field = if version == 3 { &id_bytes[..] } else { &id_bytes[2..] };
        self.infos_changed = true;
        self.infos.push(boxed(b"infe", &[&[version, 0, 0, 0], id_field, &[0, 0], kind, name, content_type])?);
        self.items.push(Item { id, kind: *kind, content_type: content_type.to_vec() });
        self.locations.push(Location { id, method: 0, data_reference: 0, extents, appended: true });
        if id > 0xFFFF && self.location_version < 2 {
            return Err("Save not supported: AVIF with more than 65535 items".into());
        }
        let references = self.references.get_or_insert_with(|| vec![0; 4]);
        let wide = references.first() != Some(&0);
        let primary = self.primary.to_be_bytes();
        let ids = if wide { [&id_bytes[..], &primary[..]] } else { [&id_bytes[2..], &primary[2..]] };
        if !wide && (id > 0xFFFF || self.primary > 0xFFFF) {
            return Err("Save not supported: AVIF with more than 65535 items".into());
        }
        let reference = boxed(b"cdsc", &[ids[0], &[0, 1], ids[1]])?;
        references.extend_from_slice(&reference);
        Ok(())
    }

    fn property_index(&mut self, raw: Vec<u8>) -> Result<u16, String> {
        let at = match self.properties.iter().position(|property| *property == raw) {
            Some(at) => at,
            None => {
                self.properties.push(raw);
                self.properties.len() - 1
            }
        };
        u16::try_from(at + 1).ok().filter(|index| *index < 0x8000).ok_or("Save not supported: AVIF with more than 32767 properties".into())
    }

    /// Sets irot and imir of the primary item and, in an image sequence, of the colour track.
    fn set_transform(&mut self, orient: Orient) -> Result<(), String> {
        let transforms = transform_boxes(orient)?;
        let mut added = Vec::new();
        for transform in &transforms {
            added.push((true, self.property_index(transform.clone())?));
        }
        let primary = self.primary;
        if !self.associations.iter().any(|association| association.item == primary) {
            self.associations.push(Association { item: primary, properties: Vec::new() });
        }
        let properties = &self.properties;
        let list = self.associations.iter_mut().find(|association| association.item == primary).ok_or(DAMAGED)?;
        let transform =
            |(_, index): &(bool, u16)| properties.get(usize::from(*index).wrapping_sub(1)).is_some_and(|raw| is_transform(raw));
        let before = list.properties.clone();
        let at = list.properties.iter().position(transform).unwrap_or(list.properties.len());
        list.properties.retain(|entry| !transform(entry));
        list.properties.splice(at..at, added);
        if list.properties.len() > usize::from(u8::MAX) {
            return Err("Save not supported: AVIF with more than 255 properties of one item".into());
        }
        if list.properties != before {
            (self.structure_changed, self.properties_changed) = (true, true);
        }
        if let Some(range) = self.sequence.clone() {
            let old = &self.file[range];
            let new = rebuilt(old, &[b"trak", b"mdia", b"minf", b"stbl", b"stsd"], &transforms)?;
            self.new_sequence = (new != old).then_some(new);
        }
        Ok(())
    }

    fn add_primary_property(&mut self, raw: Vec<u8>) -> Result<(), String> {
        let index = self.property_index(raw)?;
        let primary = self.primary;
        let list = self.associations.iter_mut().find(|association| association.item == primary).ok_or(DAMAGED)?;
        list.properties.push((false, index));
        (self.structure_changed, self.properties_changed) = (true, true);
        Ok(())
    }

    fn information(&self) -> Result<Vec<u8>, String> {
        let count = (self.infos.len() as u32).to_be_bytes();
        let wide = self.info_flags.first() != Some(&0) || self.infos.len() > 0xFFFF;
        let mut flags = self.info_flags.clone();
        flags[0] = u8::from(wide);
        let mut parts: Vec<&[u8]> = vec![&flags, if wide { &count[..] } else { &count[2..] }];
        parts.extend(self.infos.iter().map(|info| info.as_slice()));
        boxed(b"iinf", &parts)
    }

    fn properties_box(&self) -> Result<Vec<u8>, String> {
        let parts: Vec<&[u8]> = self.properties.iter().map(|property| property.as_slice()).collect();
        let container = boxed(b"ipco", &parts)?;
        let wide_items = self.associations.iter().any(|association| association.item > 0xFFFF);
        let wide_index = self.associations.iter().flat_map(|association| association.properties.iter()).any(|(_, index)| *index > 0x7F);
        let mut list = vec![u8::from(wide_items), 0, 0, u8::from(wide_index)];
        list.extend_from_slice(&(self.associations.len() as u32).to_be_bytes());
        for association in &self.associations {
            push_sized(&mut list, u64::from(association.item), if wide_items { 4 } else { 2 });
            list.push(association.properties.len() as u8);
            for (essential, index) in &association.properties {
                if wide_index {
                    push_sized(&mut list, u64::from(*index) | u64::from(*essential) << 15, 2);
                } else {
                    push_sized(&mut list, u64::from(*index) | u64::from(*essential) << 7, 1);
                }
            }
        }
        boxed(b"iprp", &[&container, &boxed(b"ipma", &[&list])?])
    }

    /// Writes iloc with absolute offsets; `moved` gives the new place of an offset of the original file.
    fn locations_box(&self, offset_size: usize, moved: &Moved, tail_at: u64) -> Result<Vec<u8>, String> {
        let wide = self.location_version >= 2;
        let lengths = self.locations.iter().flat_map(|location| location.extents.iter()).map(|extent| extent.length);
        let length_size = if lengths.max().unwrap_or(0) > u64::from(u32::MAX) { 8 } else { 4 };
        let sizes = (offset_size << 4 | length_size) as u8;
        let mut out = vec![self.location_version, 0, 0, 0, sizes, self.index_size as u8];
        push_sized(&mut out, self.locations.len() as u64, if wide { 4 } else { 2 });
        for location in &self.locations {
            push_sized(&mut out, u64::from(location.id), if wide { 4 } else { 2 });
            if self.location_version > 0 {
                push_sized(&mut out, u64::from(location.method), 2);
            }
            push_sized(&mut out, u64::from(location.data_reference), 2);
            push_sized(&mut out, location.extents.len() as u64, 2);
            for extent in &location.extents {
                let in_file = location.method == 0 && location.data_reference == 0;
                let offset = if location.appended {
                    tail_at + extent.offset
                } else if in_file {
                    moved.place(extent.offset)?
                } else {
                    extent.offset
                };
                if offset_size == 4 && offset > u64::from(u32::MAX) {
                    return Err(DAMAGED.into());
                }
                push_sized(&mut out, extent.index, self.index_size);
                push_sized(&mut out, offset, offset_size);
                push_sized(&mut out, extent.length, length_size);
            }
        }
        boxed(b"iloc", &[&out])
    }

    fn meta(&self, offset_size: usize, moved: &Moved, tail_at: u64) -> Result<Vec<u8>, String> {
        let mut parts: Vec<Vec<u8>> = Vec::new();
        let references = match &self.references {
            Some(references) => Some(boxed(b"iref", &[references])?),
            None => None,
        };
        for (kind, raw) in &self.children {
            parts.push(match kind {
                b"iinf" if self.infos_changed => self.information()?,
                b"iloc" => self.locations_box(offset_size, moved, tail_at)?,
                b"iref" => references.clone().ok_or(DAMAGED)?,
                b"iprp" if self.properties_changed => self.properties_box()?,
                _ => raw.clone(),
            });
            if kind == b"iinf" && self.child(b"iref").is_none() {
                parts.extend(references.clone());
            }
        }
        let mut slices: Vec<&[u8]> = vec![self.meta_flags];
        slices.extend(parts.iter().map(|part| part.as_slice()));
        boxed(b"meta", &slices)
    }

    fn write(mut self) -> Result<Vec<u8>, String> {
        let mut moved = Moved(Vec::new());
        let mut out = self.file.to_vec();
        if self.structure_changed || self.new_sequence.is_some() {
            let tail = if self.tail.is_empty() { Vec::new() } else { boxed(b"mdat", &[&self.tail])? };
            let meta = self.meta_start..self.meta_end;
            let sequence = self.sequence.clone().zip(self.new_sequence.take());
            let other = sequence.as_ref().map_or(0, |(range, new)| new.len() as i64 - range.len() as i64) + tail.len() as i64;
            let fits = |size: usize| self.file.len() as i64 + size as i64 - meta.len() as i64 + other <= i64::from(u32::MAX);
            let offset_size = if fits(self.meta(4, &moved, 0)?.len()) { 4 } else { 8 };
            let meta_size = self.meta(offset_size, &moved, 0)?.len();
            moved.0.push((meta.clone(), meta_size as i64 - meta.len() as i64));
            if let Some((range, new)) = &sequence {
                moved.0.push((range.clone(), new.len() as i64 - range.len() as i64));
            }
            let tail_at = moved.place(self.file.len() as u64)? + 8;
            let mut parts = vec![(meta, self.meta(offset_size, &moved, tail_at)?)];
            parts.extend(sequence);
            parts.sort_by_key(|(range, _)| range.start);
            out.clear();
            let mut at = 0;
            for (range, new) in &parts {
                out.extend_from_slice(&self.file[at..range.start]);
                out.extend_from_slice(new);
                at = range.end;
            }
            out.extend_from_slice(&self.file[at..]);
            out.extend_from_slice(&tail);
            move_chunk_offsets(&mut out, &moved)?;
        }
        for (at, bytes) in std::mem::take(&mut self.patches) {
            let at = moved.place(at as u64)? as usize;
            out.get_mut(at..at + bytes.len()).ok_or(DAMAGED)?.copy_from_slice(&bytes);
        }
        Ok(out)
    }
}

/// The parts of the original file that get another length, each with the number of bytes it grows by.
struct Moved(Vec<(std::ops::Range<usize>, i64)>);

impl Moved {
    fn place(&self, offset: u64) -> Result<u64, String> {
        let mut place = offset;
        for (range, grown) in &self.0 {
            if offset >= range.end as u64 {
                place = place.checked_add_signed(*grown).ok_or(DAMAGED)?;
            } else if offset >= range.start as u64 {
                return Err("Save not supported: AVIF file structure".into());
            }
        }
        Ok(place)
    }
}

const SEQUENCE: &str = "Save not supported: AVIF sequence structure";
const SAMPLE_ENTRY: usize = 78;

fn transform_boxes(orient: Orient) -> Result<Vec<Vec<u8>>, String> {
    let (turns, mirror) = match (orient.transpose, orient.flip_x, orient.flip_y) {
        (false, false, false) => (0, None),
        (false, true, false) => (0, Some(1)),
        (false, true, true) => (2, None),
        (false, false, true) => (0, Some(0)),
        (true, false, false) => (1, Some(0)),
        (true, true, false) => (3, None),
        (true, true, true) => (3, Some(0)),
        (true, false, true) => (1, None),
    };
    let mut list = Vec::new();
    if turns != 0 {
        list.push(boxed(b"irot", &[&[turns]])?);
    }
    if let Some(axis) = mirror {
        list.push(boxed(b"imir", &[&[axis]])?);
    }
    Ok(list)
}

fn is_alpha_track(track: &[u8]) -> bool {
    boxes(&track[8..]).is_ok_and(|children| children.iter().any(|child| &child.kind == b"tref" && child.body.get(4..8) == Some(b"auxl")))
}

/// Rebuilds the box with the transforms in the first sample entry of the colour track: libavif reads the transforms of
/// an image sequence there and not from the meta box.
fn rebuilt(raw: &[u8], path: &[&Kind], transforms: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let entry = boxes(raw)?.into_iter().next().ok_or(DAMAGED)?;
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let Some((next, rest)) = path.split_first() else {
        let description = entry.body.get(8..).ok_or(DAMAGED)?;
        let entries = boxes(description)?;
        let first = entries.first().ok_or(SEQUENCE)?;
        let fields = first.body.get(..SAMPLE_ENTRY).ok_or(SEQUENCE)?;
        parts.extend(boxes(&first.body[SAMPLE_ENTRY..])?.iter().filter(|child| !is_transform(child.raw)).map(|child| child.raw.to_vec()));
        parts.extend(transforms.iter().cloned());
        let mut slices: Vec<&[u8]> = vec![fields];
        slices.extend(parts.iter().map(|part| part.as_slice()));
        let first = boxed(&first.kind, &slices)?;
        return boxed(&entry.kind, &[&entry.body[..8], &first, &description[entries[0].raw.len()..]]);
    };
    let mut found = false;
    for child in boxes(entry.body)? {
        if !found && &child.kind == *next && !(*next == b"trak" && is_alpha_track(child.raw)) {
            parts.push(rebuilt(child.raw, rest, transforms)?);
            found = true;
        } else {
            parts.push(child.raw.to_vec());
        }
    }
    if !found {
        return Err(SEQUENCE.into());
    }
    let slices: Vec<&[u8]> = parts.iter().map(|part| part.as_slice()).collect();
    boxed(&entry.kind, &slices)
}

/// An image sequence addresses its samples by file offset (stco, co64); these move with the data.
fn move_chunk_offsets(file: &mut [u8], moved: &Moved) -> Result<(), String> {
    let mut tables = Vec::new();
    let mut open = vec![(0, file.len(), 0)];
    while let Some((start, end, depth)) = open.pop() {
        for entry in boxes(&file[start..end])? {
            let body = start + entry.start + (entry.raw.len() - entry.body.len());
            let body_end = start + entry.start + entry.raw.len();
            match (depth, &entry.kind) {
                (0, b"moov") | (1, b"trak") | (2, b"mdia") | (3, b"minf") | (4, b"stbl") => open.push((body, body_end, depth + 1)),
                (0, b"moof" | b"mfra" | b"sidx") | (5, b"saio") => return Err(SEQUENCE.into()),
                (5, b"stco") => tables.push((body, body_end, 4)),
                (5, b"co64") => tables.push((body, body_end, 8)),
                _ => {}
            }
        }
    }
    for (start, end, size) in tables {
        let count = Reader::new(file.get(start + 4..end).ok_or(DAMAGED)?).sized(4)? as usize;
        let entries = file.get_mut(start + 8..end).and_then(|rest| rest.get_mut(..count * size)).ok_or(DAMAGED)?;
        for entry in entries.chunks_exact_mut(size) {
            let offset = moved.place(Reader::new(entry).sized(size)?)?;
            if size == 4 && offset > u64::from(u32::MAX) {
                return Err(SEQUENCE.into());
            }
            entry.copy_from_slice(&offset.to_be_bytes()[8 - size..]);
        }
    }
    Ok(())
}

pub fn is_animated(file: &[u8]) -> bool {
    boxes(file).is_ok_and(|top| top.iter().any(|entry| &entry.kind == b"moov"))
}

fn exif_payload(tiff: &[u8]) -> Vec<u8> {
    [&[0; 4], tiff].concat()
}

/// Sets the EXIF orientation tag and the transforms of the container (irot, imir) to the same orientation: libavif
/// and the readers built on it follow the transforms and ignore the tag.
pub fn set_orientation(file: &[u8], orient: Orient) -> Result<Vec<u8>, String> {
    let mut avif = Avif::parse(file)?;
    let value = orient.to_exif();
    match avif.exif_range() {
        Some(range) => {
            let mut tiff = file[range.clone()].to_vec();
            save_exif::set_orientation(&mut tiff, value)?;
            if tiff.len() == range.len() {
                avif.patches.push((range.start, tiff));
            } else {
                avif.set_item(b"Exif", b"Exif\0", b"", &exif_payload(&tiff))?;
            }
        }
        None => match avif.item(b"Exif", b"") {
            Some(_) => return Err("Save not supported: AVIF file structure".into()),
            None => avif.set_item(b"Exif", b"Exif\0", b"", &exif_payload(&save_exif::minimal(value)))?,
        },
    }
    avif.set_transform(orient)?;
    avif.write()
}

/// Carries EXIF, XMP, the ICC profile and the colour description of the original over to the newly encoded file.
pub fn with_metadata_of(encoded: &[u8], original: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let old = Avif::parse(original)?;
    let mut new = Avif::parse(encoded)?;
    if let Some(mut tiff) = old.exif() {
        save_exif::fit_to_new_pixels(&mut tiff, width, height);
        new.set_item(b"Exif", b"Exif\0", b"", &exif_payload(&tiff))?;
    }
    if let Some(range) = old.item(b"mime", XMP_TYPE).and_then(|id| old.range(id)) {
        new.set_item(b"mime", b"XMP\0", XMP_TYPE, &original[range])?;
    }
    let color = |avif: &Avif, kinds: &[&[u8]]| {
        avif.primary_properties()
            .find(|(_, raw)| kind_of(raw) == b"colr" && kinds.iter().any(|kind| raw.get(8..12) == Some(*kind)))
            .map(|(_, raw)| raw.to_vec())
    };
    if let Some(profile) = color(&old, &[b"prof", b"rICC"]) {
        new.add_primary_property(profile)?;
    } else if let Some(description) = color(&old, &[b"nclx"])
        && let Some(space) = description.get(12..16)
        && space != UNSPECIFIED
        && color(&new, &[b"nclx"]).is_none()
    {
        new.add_primary_property(boxed(b"colr", &[b"nclx", space, &ENCODED_AS])?)?;
    }
    new.write()
}
