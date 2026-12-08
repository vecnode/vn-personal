//! What a conversion hands back.
//!
//! The engine itself is [`vn_doc`] now: the Markdown model, the page layout, the templates
//! and the options all live in the suite, and this module re-exports them under the paths
//! every page already uses. What stays here are the two values that are about a *job*
//! rather than a document — the report a finished conversion leaves, and the prompt for a
//! folder Windows refused.

pub use vn_doc::{
    ConvertOptions, Flow, Frame, LinkColour, Palette, Paper, Spec, Template, TextAlign, Typeface, hex_rgb,
    layout, model, specimen,
};

/// One Markdown file that became a PDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedFile {
    /// The source path, as the person named it.
    pub source: String,
    /// The PDF's path.
    pub output: String,
    /// How many pages the PDF has.
    pub pages: usize,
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
/// The output folder — or the one the person chose — would not take the PDFs, so the page
/// asks for another one instead of ending in an error nobody can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPrompt {
    /// The files or folders the person asked to convert, in the order the PDF should read
    /// them.
    pub sources: Vec<String>,
    /// The page size, type size, margin and link colour they chose.
    pub options: ConvertOptions,
    /// The folder that refused the write, as the person named it.
    pub refused: String,
    /// The folder the prompt starts on: `output/` beside the executable.
    pub default: String,
    /// The operating system's own words.
    pub reason: String,
    /// Folders that answered a write test, best first.
    pub suggested: Vec<String>,
}
