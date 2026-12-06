//! The Markdown-to-PDF request, as data.
//!
//! The conversion itself is machine work and lives in `vnp-host`; this module is what a
//! page hands over and what the worker hands back.

/// The page size a document is rendered on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Paper {
    /// A4, 210 x 297 mm.
    #[default]
    A4,
    /// US Letter, 215.9 x 279.4 mm.
    Letter,
}

impl Paper {
    /// The width and height, in millimetres.
    #[must_use]
    pub fn millimetres(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::Letter => (215.9, 279.4),
        }
    }

    /// The word the page shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "Letter",
        }
    }
}

/// The colour links are printed in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkColour {
    /// The accent blue.
    #[default]
    Blue,
    /// Black, for a document that is going to a printer.
    Black,
}

impl LinkColour {
    /// The CSS colour.
    #[must_use]
    pub fn css(self) -> &'static str {
        match self {
            Self::Blue => "#1f6feb",
            Self::Black => "#1f1f1a",
        }
    }
}

/// Everything the page asks the converter for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvertOptions {
    /// The page size.
    pub paper: Paper,
    /// The body size, in points.
    pub font_size: u8,
    /// The margin, in millimetres.
    pub margin_mm: u16,
    /// The link colour.
    pub link_colour: LinkColour,
    /// Draw a page number in the footer of every page after the first.
    pub page_numbers: bool,
    /// Make a link in the Markdown clickable in the PDF.
    pub clickable_links: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            font_size: 11,
            margin_mm: 25,
            link_colour: LinkColour::Blue,
            page_numbers: true,
            clickable_links: true,
        }
    }
}

/// One Markdown file that became a PDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedFile {
    /// The source path, as the person named it.
    pub source: String,
    /// The PDF's path.
    pub output: String,
}

/// What one conversion run produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertReport {
    /// The folder the PDFs were written to.
    pub folder: String,
    /// One entry per converted file.
    pub files: Vec<ConvertedFile>,
    /// How many warnings the PDF writer reported.
    pub warnings: usize,
}

/// A conversion the operating system refused to start.
///
/// The Desktop — or the folder the person chose — would not take the output folder, so the
/// page asks for another one instead of ending in an error nobody can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPrompt {
    /// The file or folder the person asked to convert.
    pub input: String,
    /// The page size, type size, margin and link colour they chose.
    pub options: ConvertOptions,
    /// The folder that refused the write, as the person named it.
    pub refused: String,
    /// The folder the prompt starts on: the Desktop, so the field is never empty.
    pub default: String,
    /// The operating system's own words.
    pub reason: String,
    /// Folders that answered a write test, best first.
    pub suggested: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_is_the_default_and_has_its_own_size() {
        assert_eq!(Paper::default(), Paper::A4);
        assert_eq!(Paper::A4.millimetres(), (210.0, 297.0));
        assert_eq!(Paper::Letter.millimetres(), (215.9, 279.4));
    }

    #[test]
    fn the_default_options_ship_the_page_numbers_and_the_clickable_links() {
        let options = ConvertOptions::default();
        assert!(options.page_numbers, "page numbers start on");
        assert!(options.clickable_links, "links start clickable");
    }
}
