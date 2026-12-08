//! The Markdown-to-PDF request, as data.
//!
//! The conversion itself is machine work and lives in `vnp-host`; this module is what a
//! page hands over and what the worker hands back. The page templates are here too: a
//! template is a [`Spec`] of margins, type scale, palette, flow rules and furniture, which
//! the host turns into the stylesheet and the page furniture of the PDF.

mod template;

pub mod layout;
pub mod model;

pub use template::{Field, Flow, Frame, Furniture, Palette, Spec, Template, Typeface, hex_rgb};

use serde::{Deserialize, Serialize};

/// The page size a document is rendered on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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
///
/// The template supplies the defaults for the paper, the body size, the margin and the
/// flow; the fields beside it are the person's overrides, and a conversion never guesses
/// one of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertOptions {
    /// The page template.
    pub template: Template,
    /// Which of the template's parts are drawn: a cover, a contents page, a page break
    /// before every top-level section.
    pub flow: Flow,
    /// The page size.
    pub paper: Paper,
    /// The body size, in points.
    pub font_size: u8,
    /// The line height, as a percentage of the body size (`145` is 1.45).
    pub leading_percent: u16,
    /// The margin, in millimetres, on all four sides.
    pub margin_mm: u16,
    /// The link colour.
    pub link_colour: LinkColour,
    /// Draw a page number in the footer of every body page.
    pub page_numbers: bool,
    /// Make a link in the Markdown clickable in the PDF.
    pub clickable_links: bool,
    /// The title the book opens on; empty takes the Markdown's front matter.
    pub title: String,
    /// The author the cover names; empty takes the Markdown's front matter.
    pub author: String,
    /// Open the output folder when the conversion finishes.
    pub open_after: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self::for_template(Template::default())
    }
}

impl ConvertOptions {
    /// The options a template starts from before the person changes anything.
    #[must_use]
    pub fn for_template(template: Template) -> Self {
        let spec = template.spec();
        Self {
            template,
            flow: spec.flow,
            paper: Paper::A4,
            font_size: spec.typeface.body_pt,
            leading_percent: (spec.typeface.leading * 100.0).round() as u16,
            margin_mm: spec.frame.margin_mm,
            link_colour: LinkColour::Black,
            page_numbers: true,
            clickable_links: true,
            title: String::new(),
            author: String::new(),
            open_after: false,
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

    #[test]
    fn the_default_template_is_the_reading_one() {
        assert_eq!(Template::default(), Template::Folio);
        assert_eq!(ConvertOptions::default().template, Template::Folio);
    }

    #[test]
    fn each_template_has_a_distinct_id_and_label() {
        let ids: Vec<&str> = Template::ALL.iter().map(|template| template.id()).collect();
        let labels: Vec<&str> = Template::ALL.iter().map(|template| template.label()).collect();
        assert_eq!(ids.len(), 2);
        assert_eq!(labels.len(), 2);
        assert_ne!(ids[0], ids[1], "two templates cannot share an id");
        assert_ne!(labels[0], labels[1], "two templates cannot share a label");
    }

    #[test]
    fn the_working_template_asks_for_a_cover_and_a_contents_page() {
        let folio = Template::Folio.spec().flow;
        let report = Template::Report.spec().flow;
        assert!(!folio.cover, "the reading template has no cover");
        assert!(!folio.contents, "the reading template has no contents page");
        assert!(report.cover, "the working template opens on a cover");
        assert!(report.contents, "the working template has a contents page");
        assert!(
            report.section_break,
            "every section of a report starts on a new page"
        );
        assert!(report.numbered_sections, "the report numbers its sections");
    }

    #[test]
    fn a_template_chooses_the_paper_size_and_margin_it_was_designed_for() {
        let report = ConvertOptions::for_template(Template::Report);
        assert_eq!(report.template, Template::Report);
        assert_eq!(report.margin_mm, Template::Report.spec().frame.margin_mm);
        assert_eq!(
            report.font_size,
            Template::Report.spec().typeface.body_pt,
            "the body size follows the template"
        );
        assert!(report.flow.contents, "the flow follows the template");
    }

    #[test]
    fn a_stylesheet_carries_the_templates_palette_and_flow() {
        for template in Template::ALL {
            let options = ConvertOptions::for_template(template);
            let css = template.spec().stylesheet(&options);
            let spec = template.spec();
            assert!(css.contains(spec.palette.ink), "{template:?} names its ink");
            assert!(css.contains(spec.palette.accent), "{template:?} names its accent");
            assert!(css.contains("\"Inter\""), "{template:?} asks for Inter");
            assert!(
                css.contains(&format!("{}.", options.font_size)),
                "{template:?} carries the body size"
            );
        }
    }

    #[test]
    fn the_report_stylesheet_breaks_sections_and_the_reading_one_does_not() {
        let report = Template::Report
            .spec()
            .stylesheet(&ConvertOptions::for_template(Template::Report));
        assert!(report.contains("h1.section"), "the report breaks sections");
        let folio = Template::Folio
            .spec()
            .stylesheet(&ConvertOptions::for_template(Template::Folio));
        assert!(
            !folio.contains("break-before: always"),
            "the reading template runs its sections on"
        );
    }

    #[test]
    fn a_hex_colour_parses_and_a_bad_one_is_none() {
        let (r, g, b) = hex_rgb("#0F766E").expect("a hex colour");
        assert!((r - 15.0 / 255.0).abs() < 0.0001);
        assert!((g - 118.0 / 255.0).abs() < 0.0001);
        assert!((b - 110.0 / 255.0).abs() < 0.0001);
        assert_eq!(hex_rgb("not a colour"), None);
        assert_eq!(hex_rgb("#GGGGGG"), None);
        // A six-byte string that is not six characters must not panic.
        assert_eq!(hex_rgb("#ééé"), None);
    }
}
