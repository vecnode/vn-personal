//! The three bundled faces, read from their own tables.
//!
//! No system font lookup, no `fontconfig`, no CoreText: the bytes are `include_bytes!`, so
//! the same document produces the same glyph ids on Windows, Linux and macOS. Only the
//! tables a PDF needs are read — `head`, `hhea`, `maxp`, `hmtx`, `OS/2` and `cmap` — and a
//! table that is missing or short is an error, never a panic.

use std::collections::BTreeMap;

use super::{Id, Pdf, number};

/// One face: its bytes, its metrics and its character map.
pub(crate) struct Face {
    /// The PostScript name, which is also the PDF base font name.
    pub(crate) name: &'static str,
    /// The TrueType file, embedded whole. Subsetting is Phase 4.
    pub(crate) bytes: &'static [u8],
    /// Units per em, from `head`.
    units: u32,
    /// Ascent, descent, cap height and bounding box, in the 1000-unit space PDF uses.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) cap_height: f32,
    pub(crate) bbox: [f32; 4],
    /// Advance widths, in font units, one per glyph.
    widths: Vec<u16>,
    /// The character map the face actually has.
    cmap: Cmap,
}

enum Cmap {
    /// Format 4, kept as the subtable bytes because the lookup needs the arrays in place.
    Segment(Vec<u8>),
    /// Format 12: `(first, last, first glyph)` runs.
    Groups(Vec<(u32, u32, u32)>),
}

impl Face {
    /// The three faces the converter ships.
    pub(crate) fn bundled() -> anyhow::Result<Vec<Self>> {
        [
            (
                "Inter-Regular",
                include_bytes!("../../../assets/fonts/Inter-Regular.ttf") as &'static [u8],
            ),
            (
                "Inter-SemiBold",
                include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf") as &'static [u8],
            ),
            (
                "JetBrainsMono-Regular",
                include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf") as &'static [u8],
            ),
        ]
        .into_iter()
        .map(|(name, bytes)| Self::parse(name, bytes))
        .collect()
    }

    /// Read the tables a PDF font needs.
    pub(crate) fn parse(name: &'static str, bytes: &'static [u8]) -> anyhow::Result<Self> {
        let head = table(bytes, b"head").ok_or_else(|| anyhow::anyhow!("{name}: no head table"))?;
        let hhea = table(bytes, b"hhea").ok_or_else(|| anyhow::anyhow!("{name}: no hhea table"))?;
        let maxp = table(bytes, b"maxp").ok_or_else(|| anyhow::anyhow!("{name}: no maxp table"))?;
        let hmtx = table(bytes, b"hmtx").ok_or_else(|| anyhow::anyhow!("{name}: no hmtx table"))?;
        let units = u32::from(u16_at(bytes, head + 18).unwrap_or(0)).max(1);
        let scale = 1000.0 / units as f32;
        let num_glyphs = u16_at(bytes, maxp + 4).unwrap_or(0);
        let metrics = u16_at(bytes, hhea + 34).unwrap_or(0);
        let ascent = f32::from(i16_at(bytes, hhea + 4).unwrap_or(0)) * scale;
        let descent = f32::from(i16_at(bytes, hhea + 6).unwrap_or(0)) * scale;
        let os2 = table(bytes, b"OS/2");
        let cap_height = os2
            .and_then(|offset| {
                // sCapHeight exists from OS/2 version 2 on; before that the ascent is the
                // closest honest answer.
                let version = u16_at(bytes, offset)?;
                if version >= 2 {
                    i16_at(bytes, offset + 88)
                } else {
                    None
                }
            })
            .map_or(ascent, |value| f32::from(value) * scale);
        let bbox = [
            f32::from(i16_at(bytes, head + 36).unwrap_or(0)) * scale,
            f32::from(i16_at(bytes, head + 38).unwrap_or(0)) * scale,
            f32::from(i16_at(bytes, head + 40).unwrap_or(0)) * scale,
            f32::from(i16_at(bytes, head + 42).unwrap_or(0)) * scale,
        ];
        let mut widths = Vec::with_capacity(usize::from(num_glyphs));
        let mut last = 0_u16;
        for index in 0..u32::from(num_glyphs) {
            if index < u32::from(metrics) {
                last = u16_at(bytes, hmtx + index as usize * 4).unwrap_or(0);
            }
            widths.push(last);
        }
        let cmap = Cmap::read(bytes).ok_or_else(|| anyhow::anyhow!("{name}: no usable cmap"))?;
        Ok(Self {
            name,
            bytes,
            units,
            ascent,
            descent,
            cap_height,
            bbox,
            widths,
            cmap,
        })
    }

    /// The glyph id a character maps to, or `None` when the face has no glyph for it.
    pub(crate) fn glyph(&self, character: char) -> Option<u16> {
        self.cmap.lookup(character as u32)
    }

    /// The advance width of a glyph, in the 1000-unit space.
    pub(crate) fn advance(&self, glyph: u16) -> f32 {
        f32::from(self.widths.get(usize::from(glyph)).copied().unwrap_or(0)) * 1000.0 / self.units as f32
    }

    /// How wide a string is at a size, in points.
    pub(crate) fn measure(&self, value: &str, size: f32) -> f32 {
        let units: f32 = value
            .chars()
            .map(|character| self.glyph(character).map_or(0.0, |glyph| self.advance(glyph)))
            .sum();
        units * size / 1000.0
    }

    /// The glyph ids a string draws as.
    pub(crate) fn glyphs(&self, value: &str) -> Vec<u16> {
        value
            .chars()
            .map(|character| self.glyph(character).unwrap_or(0))
            .collect()
    }
}

impl Cmap {
    fn read(bytes: &[u8]) -> Option<Self> {
        let base = table(bytes, b"cmap")?;
        let count = u16_at(bytes, base + 2)?;
        let mut best: Option<(u32, usize)> = None;
        for index in 0..usize::from(count) {
            let record = base + 4 + index * 8;
            let platform = u16_at(bytes, record)?;
            let encoding = u16_at(bytes, record + 2)?;
            let offset = u32_at(bytes, record + 4)? as usize;
            let subtable = base + offset;
            let format = u16_at(bytes, subtable)?;
            // A Unicode BMP or full-repertoire subtable beats a symbol one; format 12
            // beats format 4 because it can address everything above U+FFFF.
            let rank = match (format, platform, encoding) {
                (12, 3, 10) => 4,
                (12, 0, _) => 3,
                (4, 3, 1) => 2,
                (4, 0, _) => 1,
                _ => continue,
            };
            if best.is_none_or(|(current, _)| rank > current) {
                best = Some((rank, subtable));
            }
        }
        let (_, subtable) = best?;
        match u16_at(bytes, subtable)? {
            12 => {
                let groups = u32_at(bytes, subtable + 12)?;
                let mut runs = Vec::with_capacity(groups as usize);
                for index in 0..groups as usize {
                    let at = subtable + 16 + index * 12;
                    runs.push((u32_at(bytes, at)?, u32_at(bytes, at + 4)?, u32_at(bytes, at + 8)?));
                }
                Some(Self::Groups(runs))
            }
            4 => {
                let length = u16_at(bytes, subtable + 2)? as usize;
                let end = subtable;
                Some(Self::Segment(
                    bytes.get(end..end.saturating_add(length))?.to_vec(),
                ))
            }
            _ => None,
        }
    }

    fn lookup(&self, code: u32) -> Option<u16> {
        match self {
            Self::Groups(runs) => {
                let run = runs
                    .iter()
                    .find(|(first, last, _)| code >= *first && code <= *last)?;
                Some(u16::try_from(run.2 + (code - run.0)).ok()?)
            }
            Self::Segment(bytes) => lookup_format4(bytes, code),
        }
    }
}

/// A format 4 lookup: the segments are two sorted arrays plus a delta and an offset.
fn lookup_format4(bytes: &[u8], code: u32) -> Option<u16> {
    let code = u16::try_from(code).ok()?;
    let segments = u16_at(bytes, 6)? / 2;
    let end = 14;
    let start = end + usize::from(segments) * 2 + 2;
    let delta = start + usize::from(segments) * 2;
    let range = delta + usize::from(segments) * 2;
    for index in 0..usize::from(segments) {
        let last = u16_at(bytes, end + index * 2)?;
        if code > last {
            continue;
        }
        let first = u16_at(bytes, start + index * 2)?;
        if code < first {
            return None;
        }
        let id_delta = u16_at(bytes, delta + index * 2)?;
        let id_range = u16_at(bytes, range + index * 2)?;
        if id_range == 0 {
            return Some(code.wrapping_add(id_delta));
        }
        let at = range + index * 2 + usize::from(id_range) + usize::from(code - first) * 2;
        let glyph = u16_at(bytes, at)?;
        if glyph == 0 {
            return None;
        }
        return Some(glyph.wrapping_add(id_delta));
    }
    None
}

/// Embed a face as a Type0 font, with the glyphs the document actually used mapped for
/// search and copy.
pub(crate) fn embed(pdf: &mut Pdf, face: &Face, used: &BTreeMap<u16, char>) -> Id {
    let base = face.name;
    let file = pdf.add(
        format!("<< /Length {} /Length1 {} >>", face.bytes.len(), face.bytes.len()),
        Some(face.bytes.to_vec()),
    );
    let descriptor = pdf.add(
        format!(
            "<< /Type /FontDescriptor /FontName /{} /Flags 32 /FontBBox [{} {} {} {}] \
             /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} 0 R >>",
            base,
            number(face.bbox[0]),
            number(face.bbox[1]),
            number(face.bbox[2]),
            number(face.bbox[3]),
            number(face.ascent),
            number(face.descent),
            number(face.cap_height),
        ),
        None,
    );
    let widths = width_array(face);
    let cid = pdf.add(
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {descriptor} 0 R /DW 1000 /W [0 [{widths}]] /CIDToGIDMap /Identity >>"
        ),
        None,
    );
    let to_unicode = pdf.add(
        format!("<< /Length {} >>", to_unicode_map(used).len()),
        Some(to_unicode_map(used)),
    );
    pdf.add(
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
             /DescendantFonts [{cid} 0 R] /ToUnicode {to_unicode} 0 R >>"
        ),
        None,
    )
}

/// The `/W` array: one run from glyph zero, in the 1000-unit space.
fn width_array(face: &Face) -> String {
    let mut out = String::with_capacity(face.widths.len() * 4);
    for glyph in 0..face.widths.len() {
        if glyph > 0 {
            out.push(' ');
        }
        out.push_str(&number(face.advance(glyph as u16)));
    }
    out
}

/// The `ToUnicode` CMap: glyph id to the character it stands for, in UTF-16BE.
fn to_unicode_map(used: &BTreeMap<u16, char>) -> Vec<u8> {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def /CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(&u16, &char)> = used.iter().collect();
    for chunk in entries.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (glyph, character) in chunk {
            let mut units = String::new();
            let mut buffer = [0_u16; 2];
            for unit in character.encode_utf16(&mut buffer) {
                units.push_str(&format!("{unit:04X}"));
            }
            out.push_str(&format!("<{glyph:04X}> <{units}>\n"));
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out.into_bytes()
}

/// A big-endian unsigned short, or `None` when the read would leave the table.
fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([*slice.first()?, *slice.get(1)?]))
}

/// A big-endian signed short.
fn i16_at(bytes: &[u8], offset: usize) -> Option<i16> {
    u16_at(bytes, offset).map(|value| value as i16)
}

/// A big-endian unsigned long.
fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([
        *slice.first()?,
        *slice.get(1)?,
        *slice.get(2)?,
        *slice.get(3)?,
    ]))
}

/// The offset of a table's data, from the table directory.
fn table(bytes: &[u8], tag: &[u8; 4]) -> Option<usize> {
    let count = u16_at(bytes, 4)?;
    for index in 0..usize::from(count) {
        let record = 12 + index * 16;
        if bytes.get(record..record + 4)? == tag {
            return Some(u32_at(bytes, record + 8)? as usize);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_face_reads_its_tables() {
        let faces = Face::bundled().expect("the three faces parse");
        assert_eq!(faces.len(), 3);
        for face in &faces {
            assert!(face.units > 0, "{}: no units per em", face.name);
            assert!(face.ascent > 0.0, "{}: no ascent", face.name);
            assert!(face.descent < 0.0, "{}: no descent", face.name);
            assert!(face.widths.len() > 10, "{}: no widths", face.name);
        }
    }

    #[test]
    fn a_letter_maps_to_a_glyph_with_a_width() {
        let faces = Face::bundled().expect("faces");
        let regular = faces.first().expect("a first face");
        let glyph = regular.glyph('A').expect("A has a glyph");
        assert_ne!(glyph, 0, "A is .notdef");
        assert!(regular.advance(glyph) > 0.0, "A has no advance");
        assert!(regular.glyph('ç').is_some(), "the accented range is missing");
    }

    #[test]
    fn a_word_measures_wider_than_one_of_its_letters() {
        let faces = Face::bundled().expect("faces");
        let regular = faces.first().expect("a first face");
        assert!(regular.measure("avenida", 10.0) > regular.measure("a", 10.0));
    }
}
