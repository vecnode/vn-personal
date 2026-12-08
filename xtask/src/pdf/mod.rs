//! A linear PDF writer: one object table, one content stream per page, one xref table.
//!
//! This is the Phase 0 spike. It is deliberately small and deliberately complete: every
//! dictionary is written by hand, and the only compression is what a stream does not have.
//! Phase 4 moves this module into `crates/host/src/docproc/pdf/` and adds Flate; the shape
//! of the API is what that move keeps.

pub(crate) mod font;
pub(crate) mod harness;
pub(crate) mod spike;

use std::collections::BTreeMap;

/// An object id, 1-based, as PDF numbers them.
pub(crate) type Id = u32;

struct Object {
    dict: String,
    stream: Option<Vec<u8>>,
}

/// The object table.
pub(crate) struct Pdf {
    objects: Vec<Option<Object>>,
}

impl Pdf {
    /// An empty document, before anything is added.
    pub(crate) fn new() -> Self {
        Self { objects: Vec::new() }
    }

    /// Reserve an id whose dictionary is filled in later, once the ids it refers to exist.
    pub(crate) fn reserve(&mut self) -> Id {
        // An unfilled slot is a null object, which is valid PDF and cannot produce a
        // document that a reader refuses to parse.
        self.objects.push(Some(Object {
            dict: "null".to_owned(),
            stream: None,
        }));
        self.objects.len() as Id
    }

    /// Fill a reserved id.
    pub(crate) fn put(&mut self, id: Id, dict: String, stream: Option<Vec<u8>>) {
        if let Some(slot) = self.objects.get_mut(id as usize - 1) {
            *slot = Some(Object { dict, stream });
        }
    }

    /// Add an object and return its id.
    pub(crate) fn add(&mut self, dict: String, stream: Option<Vec<u8>>) -> Id {
        let id = self.reserve();
        self.put(id, dict, stream);
        id
    }

    /// The file: header, objects, xref, trailer.
    pub(crate) fn save(&self, root: Id, info: Option<Id>) -> Vec<u8> {
        let mut out = Vec::with_capacity(64 * 1024);
        // The four bytes above 127 in the comment are the marker every reader uses to
        // decide the file is binary and must not be line-ending translated.
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (index, object) in self.objects.iter().enumerate() {
            let id = index as Id + 1;
            offsets.push(out.len() as u64);
            let Some(object) = object else { continue };
            out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            out.extend_from_slice(object.dict.as_bytes());
            if let Some(stream) = &object.stream {
                out.extend_from_slice(b"\nstream\n");
                out.extend_from_slice(stream);
                out.extend_from_slice(b"\nendstream");
            }
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len() as u64;
        out.extend_from_slice(format!("xref\n0 {}\n", self.objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for offset in &offsets {
            // An xref entry is exactly twenty bytes, so the offsets stay addressable by
            // every reader, including the ones that seek by fixed width.
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root {root} 0 R", self.objects.len() + 1).as_bytes(),
        );
        if let Some(info) = info {
            out.extend_from_slice(format!(" /Info {info} 0 R").as_bytes());
        }
        out.extend_from_slice(format!(" >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        out
    }
}

/// A number as PDF wants it: three decimals at most, no exponent, no negative zero.
pub(crate) fn number(value: f32) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A text string in the two forms PDF has: literal ASCII, or UTF-16BE with a byte-order
/// mark. Accented titles take the second form; everything else takes the first.
pub(crate) fn text(value: &str) -> String {
    if value.chars().all(|c| c.is_ascii() && !c.is_control()) {
        let mut out = String::from("(");
        for character in value.chars() {
            if matches!(character, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(character);
        }
        out.push(')');
        out
    } else {
        let mut out = String::from("<FEFF");
        for unit in value.encode_utf16() {
            out.push_str(&format!("{unit:04X}"));
        }
        out.push('>');
        out
    }
}

/// A resource name for a face: `Inter-Regular` becomes `InterRegular`.
pub(crate) fn resource_name(face: &str) -> String {
    face.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

/// The rectangle a link annotation covers.
#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// One entry of the document outline.
pub(crate) struct Bookmark {
    pub(crate) title: String,
    /// The page object this points at, filled in once the pages exist.
    pub(crate) page: Id,
    /// The top of the view, in points.
    pub(crate) top: f32,
}

/// Used glyphs, per face, so the writer knows what the `ToUnicode` map has to cover.
pub(crate) type Used = BTreeMap<&'static str, BTreeMap<u16, char>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_a_header_objects_and_a_trailer() {
        let mut pdf = Pdf::new();
        let pages = pdf.reserve();
        let page = pdf.add(
            format!("<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 100 100] >>"),
            None,
        );
        pdf.put(
            pages,
            format!("<< /Type /Pages /Kids [{page} 0 R] /Count 1 >>"),
            None,
        );
        let catalog = pdf.add(format!("<< /Type /Catalog /Pages {pages} 0 R >>"), None);
        let bytes = pdf.save(catalog, None);
        assert!(bytes.starts_with(b"%PDF-1.7"), "no header");
        assert!(bytes.ends_with(b"%%EOF\n"), "no trailer");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Type /Catalog"), "no catalog");
        assert!(text.contains("startxref"), "no xref");
    }

    #[test]
    fn a_number_is_short_and_never_negative_zero() {
        assert_eq!(number(72.0), "72");
        assert_eq!(number(72.5), "72.5");
        assert_eq!(number(-0.0001), "0");
        assert_eq!(number(f32::NAN), "0");
    }

    #[test]
    fn an_accented_string_becomes_utf16_and_a_plain_one_stays_literal() {
        assert_eq!(text("plain"), "(plain)");
        assert_eq!(text("café"), "<FEFF00630061006600E9>");
    }
}
