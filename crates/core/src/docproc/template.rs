//! The two page templates, as data.
//!
//! A template is not a file and not a script: it is a [`Spec`] of the numbers and colours
//! the converter needs, from which the host builds the stylesheet and the page furniture.
//! Nothing here touches the machine, so a template can be tested and drawn by the interface
//! without a conversion.

use serde::{Deserialize, Serialize};

use super::ConvertOptions;

/// A page template: typography, pagination rules and page furniture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Template {
    /// The reading document: one column, no cover, a title block and a continuous flow.
    #[default]
    Folio,
    /// The working document: a cover, a paginated contents page and numbered sections,
    /// each starting on a new page.
    Report,
}

impl Template {
    /// Every template, in the order the page shows them.
    pub const ALL: [Self; 2] = [Self::Folio, Self::Report];

    /// The identifier the configuration file stores.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Folio => "folio",
            Self::Report => "report",
        }
    }

    /// The name the page shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Folio => "Fólio",
            Self::Report => "Relatório",
        }
    }

    /// One sentence saying what the template is for.
    #[must_use]
    pub fn blurb(self) -> &'static str {
        match self {
            Self::Folio => "Ensaio e artigo: uma coluna, sem capa, o título no topo da primeira página.",
            Self::Report => "Documento de trabalho: capa, índice paginado e secções numeradas.",
        }
    }

    /// The spec the host renders from.
    #[must_use]
    pub fn spec(self) -> Spec {
        match self {
            Self::Folio => Spec {
                template: Self::Folio,
                frame: Frame {
                    margin_mm: 25,
                    header_band_mm: 9,
                    footer_band_mm: 10,
                },
                typeface: Typeface {
                    body_pt: 11,
                    leading: 1.53,
                    title: 2.4,
                    h1: 2.05,
                    h2: 1.38,
                    h3: 0.96,
                    eyebrow: 0.72,
                    mono: 0.86,
                    byline: 0.82,
                    subtitle: 1.18,
                    para_pt: 6.0,
                    h1_before: 26.0,
                    h2_before: 18.0,
                    h3_before: 12.0,
                },
                palette: Palette {
                    ink: "#111111",
                    muted: "#555555",
                    rule: "#CFCFCF",
                    accent: "#111111",
                    tint: "#F2F2F2",
                    code: "#F4F4F4",
                },
                flow: Flow {
                    cover: false,
                    contents: false,
                    contents_depth: 2,
                    section_break: false,
                    numbered_sections: false,
                    justified: true,
                    body_starts_at_one: true,
                },
                furniture: Furniture {
                    header: [Field::Title, Field::None],
                    footer: [Field::None, Field::Page],
                    header_rule: false,
                    centre_page_number: true,
                },
            },
            Self::Report => Spec {
                template: Self::Report,
                frame: Frame {
                    margin_mm: 22,
                    header_band_mm: 10,
                    footer_band_mm: 9,
                },
                typeface: Typeface {
                    body_pt: 10,
                    leading: 1.45,
                    title: 2.4,
                    h1: 1.7,
                    h2: 1.2,
                    h3: 0.98,
                    eyebrow: 0.7,
                    mono: 0.84,
                    byline: 0.8,
                    subtitle: 1.1,
                    para_pt: 5.0,
                    h1_before: 0.0,
                    h2_before: 15.0,
                    h3_before: 10.0,
                },
                palette: Palette {
                    ink: "#111111",
                    muted: "#555555",
                    rule: "#CFCFCF",
                    accent: "#111111",
                    tint: "#F2F2F2",
                    code: "#F4F4F4",
                },
                flow: Flow {
                    cover: true,
                    contents: true,
                    contents_depth: 2,
                    section_break: true,
                    numbered_sections: true,
                    justified: false,
                    body_starts_at_one: true,
                },
                furniture: Furniture {
                    header: [Field::Title, Field::Section],
                    footer: [Field::None, Field::Page],
                    header_rule: true,
                    centre_page_number: false,
                },
            },
        }
    }
}

/// The page a template is laid out on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// The margin, in millimetres, on all four sides.
    pub margin_mm: u16,
    /// The band above the text column where the header is drawn, in millimetres.
    pub header_band_mm: u16,
    /// The band below the text column where the footer is drawn, in millimetres.
    pub footer_band_mm: u16,
}

/// The type scale of a template.
///
/// Every size except the body and the leading is a multiple of the body size, so changing
/// the body size in the interface scales the whole page rather than only its prose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typeface {
    /// The body size, in points.
    pub body_pt: u8,
    /// The line height, as a multiple of the body size.
    pub leading: f32,
    /// The title, as a multiple of the body size.
    pub title: f32,
    /// A first-level heading, as a multiple of the body size.
    pub h1: f32,
    /// A second-level heading, as a multiple of the body size.
    pub h2: f32,
    /// A third-level heading, as a multiple of the body size.
    pub h3: f32,
    /// The header and footer text, as a multiple of the body size.
    pub eyebrow: f32,
    /// Code, as a multiple of the body size.
    pub mono: f32,
    /// The byline under a title, as a multiple of the body size.
    pub byline: f32,
    /// A subtitle, as a multiple of the body size.
    pub subtitle: f32,
    /// The space after a paragraph, in points.
    pub para_pt: f32,
    /// The space before a first-level heading, in points.
    pub h1_before: f32,
    /// The space before a second-level heading, in points.
    pub h2_before: f32,
    /// The space before a third-level heading, in points.
    pub h3_before: f32,
}

/// The colours a template prints in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Body text.
    pub ink: &'static str,
    /// Captions, bylines and the header and footer.
    pub muted: &'static str,
    /// Hairlines and rules.
    pub rule: &'static str,
    /// The template's one accent colour.
    pub accent: &'static str,
    /// The accent's pale tint, for a table's header row.
    pub tint: &'static str,
    /// The background of a code block.
    pub code: &'static str,
}

/// Which of the template's parts a conversion draws.
///
/// The template supplies the defaults; the page lets the person turn a part off, so a
/// two-page note does not need a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flow {
    /// Open on a cover page built from the front matter.
    pub cover: bool,
    /// Put a contents page after the cover.
    pub contents: bool,
    /// How deep the contents goes: `1` for first-level sections only, `2` for their
    /// subsections as well.
    pub contents_depth: u8,
    /// Start every first-level section on a new page.
    pub section_break: bool,
    /// Number the headings (`1`, `1.1`, `1.2`).
    pub numbered_sections: bool,
    /// Justify the body text.
    pub justified: bool,
    /// Number the body from one, so the cover and the contents carry no number.
    pub body_starts_at_one: bool,
}

/// The text drawn in the margin of every body page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Furniture {
    /// The header's left and right fields.
    pub header: [Field; 2],
    /// The footer's left and right fields.
    pub footer: [Field; 2],
    /// Draw a hairline under the header.
    pub header_rule: bool,
    /// Centre the page number in the footer instead of putting it on the right.
    pub centre_page_number: bool,
}

/// One field of a header or a footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Nothing.
    None,
    /// The document's title.
    Title,
    /// The section the page is in.
    Section,
    /// `3 / 12`: this page and the number of body pages.
    Page,
    /// `12`: the number of body pages.
    Pages,
    /// The document's author.
    Author,
    /// The document's date.
    Date,
}

/// Everything a template decides, before the person's overrides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    /// The template this spec came from.
    pub template: Template,
    /// The page.
    pub frame: Frame,
    /// The type scale.
    pub typeface: Typeface,
    /// The colours.
    pub palette: Palette,
    /// The pagination rules.
    pub flow: Flow,
    /// The page furniture.
    pub furniture: Furniture,
}

impl Spec {
    /// The stylesheet the engine lays the document out from.
    ///
    /// The body size and the margin are the person's, not the template's: the rest of the
    /// scale is derived from the body size so the page keeps its proportions.
    #[must_use]
    pub fn stylesheet(&self, options: &ConvertOptions) -> String {
        let spec = self;
        stylesheet(spec, options)
    }
}

/// The stylesheet, from a spec and the person's overrides.
fn stylesheet(spec: &Spec, options: &ConvertOptions) -> String {
    let body = f32::from(options.font_size);
    let (_, paper_height) = options.paper.millimetres();
    let content_height = paper_height - f32::from(options.margin_mm) * 2.0;
    let page_height = (content_height - 2.0).max(40.0);
    let mut css = String::with_capacity(8_192);
    css.push_str(BASE);
    css.push_str(match spec.template {
        Template::Folio => FOLIO,
        Template::Report => REPORT,
    });
    let align = if spec.flow.justified { "justify" } else { "left" };
    let values: [(&str, String); 22] = [
        ("@sizept", points(body)),
        (
            "@leadpt",
            points(body * (f32::from(options.leading_percent) / 100.0)),
        ),
        ("@parapt", points(spec.typeface.para_pt)),
        ("@h1size", points(body * spec.typeface.h1)),
        ("@h2size", points(body * spec.typeface.h2)),
        ("@h3size", points(body * spec.typeface.h3)),
        ("@h2before", points(spec.typeface.h2_before)),
        ("@h3before", points(spec.typeface.h3_before)),
        ("@title", points(body * spec.typeface.title)),
        ("@subtitle", points(body * spec.typeface.subtitle)),
        ("@byline", points(body * spec.typeface.byline)),
        ("@eyebrow", points(body * spec.typeface.eyebrow)),
        ("@mono", points(body * spec.typeface.mono)),
        ("@tocentry", points(body * 0.95)),
        ("@covermm", millimetres(page_height)),
        ("@tocpagemm", millimetres(page_height)),
        ("@ink", spec.palette.ink.to_owned()),
        ("@muted", spec.palette.muted.to_owned()),
        ("@rule", spec.palette.rule.to_owned()),
        ("@accent", spec.palette.accent.to_owned()),
        ("@tint", spec.palette.tint.to_owned()),
        ("@link", options.link_colour.css().to_owned()),
    ];
    for (placeholder, value) in values {
        css = css.replace(placeholder, &value);
    }
    css = css.replace("@code", spec.palette.code);
    css = css.replace("@align", align);
    css
}

/// A number with one decimal and the `pt` unit, as CSS wants it.
fn points(value: f32) -> String {
    format!("{value:.1}pt")
}

/// A number with one decimal and the `mm` unit.
fn millimetres(value: f32) -> String {
    format!("{value:.1}mm")
}

/// A colour written as `#RRGGBB`, as three components between 0 and 1.
///
/// Returns `None` for anything that is not six hexadecimal digits, so a malformed colour
/// is a missing pixel rather than a panic.
#[must_use]
pub fn hex_rgb(hex: &str) -> Option<(f32, f32, f32)> {
    let digits = hex.trim().strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 {
        return None;
    }
    let red = u8::from_str_radix(digits.get(0..2)?, 16).ok()?;
    let green = u8::from_str_radix(digits.get(2..4)?, 16).ok()?;
    let blue = u8::from_str_radix(digits.get(4..6)?, 16).ok()?;
    Some((
        f32::from(red) / 255.0,
        f32::from(green) / 255.0,
        f32::from(blue) / 255.0,
    ))
}

/// The rules every template shares: the prose, the code, the tables and the links.
const BASE: &str = r#"
html, body { margin: 0; padding: 0; background: #FFFFFF; }
body { font-family: "Inter"; font-size: @sizept; line-height: @leadpt; color: @ink; text-align: @align; }
p { margin: 0 0 @parapt 0; }
h1, h2, h3, h4, h5, h6 { font-family: "Inter SemiBold"; font-weight: normal; color: @ink; line-height: 1.22; break-after: avoid; page-break-after: avoid; }
h1 { font-size: @h1size; margin: 0 0 9pt 0; }
h2 { font-size: @h2size; margin: @h2before 0 5pt 0; }
h3 { font-size: @h3size; margin: @h3before 0 4pt 0; }
h4, h5, h6 { font-size: @h3size; margin: @h3before 0 3pt 0; }
strong, b { font-family: "Inter SemiBold"; font-weight: normal; }
em, i { font-style: italic; }
del { color: @muted; }
ul, ol { margin: 0 0 @parapt 0; padding-left: 18pt; }
li { margin: 0 0 3pt 0; }
li p { margin: 0; }
blockquote { margin: 10pt 0; padding: 0 0 0 12pt; border-left: 2pt solid @accent; color: @muted; }
blockquote p { margin: 0 0 4pt 0; }
pre { background: @code; padding: 8pt; margin: 8pt 0; white-space: pre-wrap; }
pre code { background: transparent; padding: 0; }
code { font-family: "JetBrains Mono"; font-size: @mono; background: @code; padding: 0 2pt; }
table { border-collapse: collapse; width: 100%; margin: 10pt 0; }
thead { display: table-header-group; }
th, td { padding: 4pt 5pt; text-align: left; vertical-align: top; border-bottom: 0.5pt solid @rule; }
th { font-family: "Inter SemiBold"; font-weight: normal; }
img { max-width: 100%; }
a { color: @link; text-decoration: none; }
hr { border: none; border-top: 0.5pt solid @rule; margin: 14pt 0; }
"#;

/// The reading template: a title block, a rule above every section, no cover.
const FOLIO: &str = r#"
.title-block { margin: 0 0 24pt 0; padding: 0 0 13pt 0; border-bottom: 0.8pt solid @rule; }
.eyebrow { font-size: @eyebrow; letter-spacing: 0.14em; text-transform: uppercase; color: @accent; margin: 0 0 9pt 0; }
.title { font-size: @title; line-height: 1.1; margin: 0 0 5pt 0; }
.subtitle { font-size: @subtitle; color: @muted; margin: 0 0 7pt 0; }
.byline { font-size: @byline; color: @muted; margin: 0; }
h1 { margin: 26pt 0 9pt 0; padding-top: 10pt; border-top: 0.6pt solid @rule; }
h3 { text-transform: uppercase; letter-spacing: 0.08em; color: @muted; }
"#;

/// The working template: a cover with a verdigris band, a contents page, numbered sections.
const REPORT: &str = r#"
.cover { height: @covermm; }
.cover .band { border: 1.4pt solid @ink; height: 46mm; padding: 15mm 12mm 0 12mm; }
.cover .title { color: @ink; font-size: @title; line-height: 1.12; margin: 0; }
.cover .subtitle { color: @muted; font-size: @subtitle; margin: 7pt 0 0 0; }
.cover .meta { margin: 18mm 0 6pt 0; font-size: @byline; color: @muted; }
.cover .cover-rule { width: 44mm; height: 1pt; background: @ink; margin: 12pt 0 0 0; }
.toc.after-cover { break-before: always; page-break-before: always; }
.doc-body.break { break-before: always; page-break-before: always; }
.doc-break { break-before: always; page-break-before: always; }
h1 { margin: 0 0 10pt 0; }
h1.section { break-before: always; page-break-before: always; }
h2 { margin-top: @h2before; }
.num { color: @accent; }
.toc-heading { font-size: @h1size; margin: 0 0 16pt 0; }
.toc-page { height: @tocpagemm; }
.toc-row { display: flex; justify-content: space-between; border-bottom: 0.5pt solid @rule; padding: 4.5pt 0; }
.toc-title { font-size: @tocentry; }
.toc-number { font-size: @tocentry; color: @muted; text-align: right; }
.toc-note { font-size: @tocentry; color: @muted; margin-top: 6pt; }
thead th { background: @tint; color: @ink; }
"#;
