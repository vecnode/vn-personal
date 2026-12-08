//! The three bundled faces, read from their own tables.
//!
//! No system font lookup, no `fontconfig`, no CoreText: the bytes are `include_bytes!`, so
//! the same words measure the same on Windows, Linux and macOS. Only the tables a measure
//! or an embed needs are read — `head`, `hhea`, `maxp`, `hmtx`, `OS/2` and `cmap` — and a
//! table that is missing or short is an error, never a panic.
//!
//! This is the application's copy. The harness keeps its own until Phase 4 moves the writer
//! here; at that point this file grows the embedding half and `xtask/src/pdf/font.rs` goes.

use vnp_core::docproc::layout::{Face, Metrics};

/// One face: its bytes, its metrics and its character map.
pub(crate) struct Font {
    /// The PostScript name, which is also the PDF base font name.
    pub(crate) name: &'static str,
    /// The TrueType file, embedded whole until a subsetter earns its place.
    pub(crate) bytes: &'static [u8],
    /// Units per em, from `head`.
    pub(crate) units: u32,
    /// Ascent, in the 1000-unit space.
    pub(crate) ascent: f32,
    /// Descent, in the 1000-unit space (negative).
    pub(crate) descent: f32,
    /// The space the face asks for between two lines, in the 1000-unit space.
    pub(crate) line_gap: f32,
    /// The cap height, in the 1000-unit space.
    pub(crate) cap_height: f32,
    /// The bounding box, in the 1000-unit space.
    pub(crate) bbox: [f32; 4],
    /// Advance widths, in font units, one per glyph.
    pub(crate) widths: Vec<u16>,
    /// The character map the face actually has.
    cmap: Cmap,
}

enum Cmap {
    /// Format 4, kept as the subtable bytes because the lookup needs the arrays in place.
    Segment(Vec<u8>),
    /// Format 12: `(first, last, first glyph)` runs.
    Groups(Vec<(u32, u32, u32)>),
}

/// The three faces, in the order [`Face`] names them.
pub(crate) fn bundled() -> anyhow::Result<[Font; 3]> {
    Ok([
        Font::parse(
            "Inter-Regular",
            include_bytes!("../../../../assets/fonts/Inter-Regular.ttf"),
        )?,
        Font::parse(
            "Inter-SemiBold",
            include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
        )?,
        Font::parse(
            "JetBrainsMono-Regular",
            include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf"),
        )?,
    ])
}

impl Font {
    /// Read the tables a measure needs.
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
        let line_gap = f32::from(i16_at(bytes, hhea + 8).unwrap_or(0)) * scale;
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
            line_gap,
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

    /// The glyph ids a string draws as, one per character.
    pub(crate) fn glyphs(&self, value: &str) -> Vec<u16> {
        value
            .chars()
            .map(|character| self.glyph(character).unwrap_or(0))
            .collect()
    }

    /// The advance width of a glyph, in the 1000-unit space.
    pub(crate) fn advance(&self, glyph: u16) -> f32 {
        f32::from(self.widths.get(usize::from(glyph)).copied().unwrap_or(0)) * 1000.0 / self.units as f32
    }

    /// How wide a string is at a size, in points.
    ///
    /// The width comes from shaping, not from a sum of advances: the faces carry their kern
    /// pairs and their ligatures in GPOS and GSUB, and a line broken on advances alone comes
    /// out up to 0.8 % wider than the engine this replaces — enough to move a word to the
    /// next line. `harfrust` is already compiled for the window, through `epaint`.
    ///
    /// A string that cannot be shaped falls back to the advance widths of its characters,
    /// which is what a reader without the shaping tables would do.
    pub(crate) fn measure(&self, value: &str, size: f32) -> f32 {
        match self.shaped(value) {
            Some(units) => units * size / self.units as f32,
            None => self.units_of(value) * size / 1000.0,
        }
    }

    /// The shaped advance of a string, in font units.
    fn shaped(&self, value: &str) -> Option<f32> {
        let font = harfrust::FontRef::from_index(self.bytes, 0).ok()?;
        let data = harfrust::ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
        let mut buffer = harfrust::UnicodeBuffer::new();
        buffer.set_direction(harfrust::Direction::LeftToRight);
        buffer.push_str(value);
        let shaped = shaper.shape(buffer, harfrust::ShapeOptions::default());
        let units: i32 = shaped
            .glyph_positions()
            .iter()
            .map(|position| position.x_advance)
            .sum();
        Some(units as f32)
    }

    /// The sum of the characters' advance widths, in the 1000-unit space.
    fn units_of(&self, value: &str) -> f32 {
        value
            .chars()
            .map(|character| self.glyph(character).map_or(0.0, |glyph| self.advance(glyph)))
            .sum()
    }
}

/// The three faces, as the layout asks for them.
pub struct Faces([Font; 3]);

impl Faces {
    /// Read the three faces the converter ships.
    pub fn bundled() -> anyhow::Result<Self> {
        Ok(Self(bundled()?))
    }

    /// The face behind a role.
    pub(crate) fn get(&self, face: Face) -> &Font {
        &self.0[face as usize % 3]
    }
}

impl Metrics for Faces {
    fn advance(&self, face: Face, size: f32, text: &str) -> f32 {
        self.get(face).measure(text, size)
    }

    fn ascent(&self, face: Face, size: f32) -> f32 {
        self.get(face).ascent * size / 1000.0
    }

    fn descent(&self, face: Face, size: f32) -> f32 {
        self.get(face).descent * size / 1000.0
    }

    fn line_gap(&self, face: Face, size: f32) -> f32 {
        self.get(face).line_gap * size / 1000.0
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
                Some(Self::Segment(
                    bytes.get(subtable..subtable.saturating_add(length))?.to_vec(),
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
        let faces = bundled().expect("the three faces parse");
        for face in &faces {
            assert!(face.units > 0, "{}: no units per em", face.name);
            assert!(face.ascent > 0.0, "{}: no ascent", face.name);
            assert!(face.descent < 0.0, "{}: no descent", face.name);
            assert!(face.widths.len() > 10, "{}: no widths", face.name);
        }
    }

    #[test]
    fn a_letter_maps_to_a_glyph_with_a_width() {
        let faces = bundled().expect("faces");
        let regular = faces.first().expect("a first face");
        let glyph = regular.glyph('A').expect("A has a glyph");
        assert_ne!(glyph, 0, "A is .notdef");
        assert!(regular.advance(glyph) > 0.0, "A has no advance");
        assert!(regular.glyph('ç').is_some(), "the accented range is missing");
    }

    #[test]
    fn a_wide_string_measures_wider_than_a_narrow_one() {
        let faces = bundled().expect("faces");
        let regular = faces.first().expect("a first face");
        assert!(regular.measure("avendia", 10.0) > regular.measure("lll", 10.0));
        assert!(regular.measure("avendia", 20.0) > regular.measure("avendia", 10.0));
    }
}

#[cfg(test)]
mod parity {
    use super::*;

    /// The three sentences the corpus is made of: prose, accents and a wide line.
    const LINES: [&str; 3] = [
        "Um conversor de Markdown para PDF, sem contentor, sem TeX e sem rede.",
        "O documento é composto nesta máquina, a partir das mesmas três famílias.",
        "ação, coração, ã, ç, é, ü — o mapa ToUnicode cobre cada um deles.",
    ];

    /// Our advance widths against the engine we are replacing, per word and per line.
    #[test]
    fn our_metrics_agree_with_the_engine_we_are_replacing() {
        let faces = Faces::bundled().expect("the three faces");
        let bytes: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
        let mut warnings = Vec::new();
        let parsed =
            printpdf::ParsedFont::from_bytes(bytes, 0, &mut warnings).expect("printpdf parses Inter");

        let mut worst_word = 0.0_f32;
        let mut worst_line = 0.0_f32;
        for size in [9.0_f32, 10.5, 12.0] {
            for line in LINES {
                let ours = faces.advance(Face::Regular, size, line);
                let theirs = printpdf::shape_line(&parsed, line, printpdf::Pt(size))
                    .expect("the line shapes")
                    .width
                    .0;
                let delta = (ours - theirs).abs();
                worst_line = worst_line.max(delta);
                println!(
                    "{size} pt: ours {ours:.2}, printpdf {theirs:.2}, delta {delta:.2} pt ({:.2}%)",
                    delta * 100.0 / theirs.max(0.01)
                );
                for word in line.split_whitespace() {
                    let ours = faces.advance(Face::Regular, size, word);
                    let theirs = printpdf::shape_line(&parsed, word, printpdf::Pt(size))
                        .expect("the word shapes")
                        .width
                        .0;
                    worst_word = worst_word.max((ours - theirs).abs());
                }
            }
        }
        println!("worst word {worst_word:.3} pt, worst line {worst_line:.3} pt");
        assert!(
            worst_word <= 0.01,
            "a word measured {worst_word:.3} pt away from printpdf"
        );
        assert!(
            worst_line <= 0.01,
            "a line measured {worst_line:.3} pt away from printpdf"
        );
    }
}
