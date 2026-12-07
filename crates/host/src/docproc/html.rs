//! The document's HTML: its body, its cover, its contents page and the wrapper they share.
//!
//! The body is still `pulldown-cmark`'s: the same markup, with a heading turned into a
//! numbered, optionally page-breaking one. The cover and the contents page are built here
//! because they are not Markdown — they are what a template adds to it.

use std::collections::BTreeMap;

use pulldown_cmark::{Options, Parser, html};
use vnp_core::docproc::{ConvertOptions, Flow};

use super::outline::{Heading, Meta, Outline};

/// The Markdown extensions the converter accepts.
pub(super) fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options
}

/// The body, with its headings decorated for the template.
pub(super) fn render_body(
    markdown: &str,
    options: &ConvertOptions,
    dimensions: &BTreeMap<String, (u32, u32)>,
    outline: &Outline,
) -> String {
    let parser = Parser::new_ext(markdown, markdown_options());
    let mut body = String::new();
    html::push_html(&mut body, parser);
    for (destination, (width, height)) in dimensions {
        let from = format!("src=\"{destination}\"");
        let to = format!("src=\"{destination}\" style=\"width:{width}px;height:{height}px\"");
        body = body.replace(&from, &to);
    }
    decorate(&body, outline, &options.flow)
}

/// The whole document the engine lays out.
///
/// `contents` is the finished contents block, or `None`; `cover` is the finished cover, or
/// `None`. The body always sits in a `<main>`, which starts a new page when anything comes
/// before it.
pub(super) fn assemble(
    cover: Option<&str>,
    contents: Option<&str>,
    body: &str,
    options: &ConvertOptions,
) -> String {
    let css = options.template.spec().stylesheet(options);
    let mut document = String::with_capacity(css.len() + body.len() + 512);
    document.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><style>");
    document.push_str(&css);
    document.push_str("</style></head><body>");
    if let Some(cover) = cover {
        document.push_str(cover);
    }
    if let Some(contents) = contents {
        document.push_str(contents);
    }
    let starts_a_page = cover.is_some() || contents.is_some();
    document.push_str("<main class=\"doc-body");
    if starts_a_page {
        document.push_str(" break");
    }
    document.push_str("\">");
    document.push_str(body);
    document.push_str("</main></body></html>");
    document
}

/// The title block a template without a cover puts above the first page's prose.
///
/// A document with no front matter gets no block: it already opens on its own heading, and
/// a title invented from the file name would be a second, worse title.
pub(super) fn title_block(meta: &Meta, fallback: &str) -> String {
    if meta.is_empty() {
        return String::new();
    }
    let mut block = String::from("<header class=\"title-block\">");
    if let Some(date) = meta
        .date
        .as_deref()
        .map(str::trim)
        .filter(|date| !date.is_empty())
    {
        block.push_str("<div class=\"eyebrow\">");
        block.push_str(&escape_html(date));
        block.push_str("</div>");
    }
    let title = meta
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(fallback);
    block.push_str("<div class=\"title\">");
    block.push_str(&escape_html(title));
    block.push_str("</div>");
    if let Some(subtitle) = &meta.subtitle {
        let subtitle = subtitle.trim();
        if !subtitle.is_empty() {
            block.push_str("<div class=\"subtitle\">");
            block.push_str(&escape_html(subtitle));
            block.push_str("</div>");
        }
    }
    if let Some(author) = &meta.author {
        let author = author.trim();
        if !author.is_empty() {
            block.push_str("<div class=\"byline\">");
            block.push_str(&escape_html(author));
            block.push_str("</div>");
        }
    }
    block.push_str("</header>");
    block
}

/// The cover page, built from the front matter.
///
/// The title falls back to the file's name, because a cover with no title is a blank page
/// pretending to be a cover.
pub(super) fn cover(meta: &Meta, fallback: &str) -> String {
    let title = meta
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(fallback);
    let mut page = String::new();
    page.push_str("<section class=\"cover\"><div class=\"band\"><div class=\"title\">");
    page.push_str(&escape_html(title));
    page.push_str("</div>");
    if let Some(subtitle) = &meta.subtitle {
        let subtitle = subtitle.trim();
        if !subtitle.is_empty() {
            page.push_str("<div class=\"subtitle\">");
            page.push_str(&escape_html(subtitle));
            page.push_str("</div>");
        }
    }
    page.push_str("</div>");
    if let Some(author) = &meta.author {
        let author = author.trim();
        if !author.is_empty() {
            page.push_str("<div class=\"meta\">");
            page.push_str(&escape_html(author));
            page.push_str("</div>");
        }
    }
    if let Some(date) = &meta.date {
        let date = date.trim();
        if !date.is_empty() {
            page.push_str("<div class=\"meta\">");
            page.push_str(&escape_html(date));
            page.push_str("</div>");
        }
    }
    page.push_str("<div class=\"cover-rule\"></div></section>");
    page
}

/// The contents block and the number of pages it takes.
pub(super) struct Contents {
    /// The HTML block, with or without page numbers.
    pub(super) html: String,
    /// How many pages the block occupies. The body starts after exactly this many.
    pub(super) pages: usize,
}

/// Build the contents page.
///
/// The number column is the same width whether or not the numbers are known, so the block
/// occupies the same number of pages in the layout that finds the headings and in the one
/// that prints them. That is what lets the second pass print a number the first pass found.
pub(super) fn contents(
    outline: &Outline,
    options: &ConvertOptions,
    numbers: Option<&[Option<usize>]>,
) -> Contents {
    let depth = options.flow.contents_depth.max(1);
    let mut entries: Vec<(usize, &Heading)> = outline
        .headings
        .iter()
        .enumerate()
        .filter(|(_, heading)| heading.level <= depth)
        .collect();
    if entries.is_empty() {
        return Contents {
            html: String::new(),
            pages: 0,
        };
    }
    let rows = rows_per_page(options);
    let capacity = rows.saturating_mul(3);
    let mut hidden = 0_usize;
    if entries.len() > capacity {
        hidden = entries.len() - capacity.saturating_sub(1);
        entries.truncate(capacity.saturating_sub(1));
    }
    let pages = entries.len().div_ceil(rows).max(1);

    let mut block = String::new();
    block.push_str("<div class=\"toc");
    if options.flow.cover {
        block.push_str(" after-cover");
    }
    block.push_str("\">");
    for (page_index, chunk) in entries.chunks(rows).enumerate() {
        block.push_str("<div class=\"toc-page\">");
        if page_index == 0 {
            block.push_str("<div class=\"toc-heading\">Índice</div>");
        }
        for (index, heading) in chunk {
            let number = numbers.and_then(|numbers| numbers.get(*index)).copied().flatten();
            block.push_str("<div class=\"toc-row\"><span class=\"toc-title\">");
            block.push_str(&escape_html(&truncate(&heading.text, 96)));
            block.push_str("</span><span class=\"toc-number\">");
            match number {
                Some(number) => block.push_str(&number.to_string()),
                None => block.push('—'),
            }
            block.push_str("</span></div>");
        }
        if hidden > 0 && page_index + 1 == pages {
            block.push_str(&format!(
                "<div class=\"toc-note\">… e mais {hidden} secção(ões)</div>"
            ));
        }
        block.push_str("</div>");
    }
    block.push_str("</div>");
    Contents { html: block, pages }
}

/// How many contents rows fit on a page, with room to spare.
///
/// Being wrong on the high side would make the contents spill onto a page the body's
/// numbers did not account for, so the estimate is deliberately conservative.
fn rows_per_page(options: &ConvertOptions) -> usize {
    let (_, height) = options.paper.millimetres();
    let content_mm = height - f32::from(options.margin_mm) * 2.0;
    let content_pt = content_mm * 72.0 / 25.4;
    let row_pt = f32::from(options.font_size) * 1.75;
    let heading_pt = 46.0;
    let rows = ((content_pt - heading_pt - 4.0) / row_pt).floor();
    if rows.is_finite() && rows > 8.0 {
        (rows as usize).min(34)
    } else {
        8
    }
}

/// Insert every heading's number and, where the flow asks, a page break before its section.
fn decorate(body: &str, outline: &Outline, flow: &Flow) -> String {
    let mut decorated = String::with_capacity(body.len() + 32 * outline.headings.len());
    let mut rest = body;
    let mut first_section = true;
    for heading in &outline.headings {
        let open = format!("<h{}>", heading.level);
        let Some(at) = rest.find(&open) else {
            break;
        };
        decorated.push_str(&rest[..at]);
        let breaks = heading.level == 1 && flow.section_break && !first_section;
        if heading.level == 1 {
            first_section = false;
        }
        decorated.push_str("<h");
        decorated.push_str(&heading.level.to_string());
        if breaks {
            decorated.push_str(" class=\"section\"");
        }
        decorated.push('>');
        if !heading.number.is_empty() {
            decorated.push_str("<span class=\"num\">");
            decorated.push_str(&heading.number);
            decorated.push_str("</span> ");
        }
        rest = &rest[at + open.len()..];
    }
    decorated.push_str(rest);
    decorated
}

/// Cut a line of text to `max` characters, ending it with an ellipsis when it was cut.
fn truncate(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max * 4));
    for (count, character) in text.chars().enumerate() {
        if count >= max {
            out.push('…');
            break;
        }
        out.push(character);
    }
    out
}

/// Escape the five characters that end an HTML run.
pub(super) fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(character),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vnp_core::docproc::Template;

    fn report() -> ConvertOptions {
        ConvertOptions::for_template(Template::Report)
    }

    fn folio() -> ConvertOptions {
        ConvertOptions::for_template(Template::Folio)
    }

    fn outline_of(markdown: &str, options: &ConvertOptions) -> Outline {
        super::super::outline::outline(markdown, &options.flow)
    }

    #[test]
    fn a_cover_escapes_its_title_and_names_the_file_when_there_is_none() {
        let meta = Meta {
            title: Some("<A & B>".to_owned()),
            ..Meta::default()
        };
        let page = cover(&meta, "fallback");
        assert!(page.contains("&lt;A &amp; B&gt;"));
        assert!(!page.contains("fallback"), "the front matter wins");
        let page = cover(&Meta::default(), "reports/note.md");
        assert!(page.contains("reports/note.md"), "the file names the cover");
    }

    #[test]
    fn a_numbered_heading_gets_its_number_and_the_first_section_does_not_break() {
        let options = report();
        let markdown = "# One\n\ntext\n\n# Two\n\ntext";
        let outline = outline_of(markdown, &options);
        let body = render_body(markdown, &options, &BTreeMap::new(), &outline);
        assert!(body.contains("<h1><span class=\"num\">1</span> One</h1>"));
        assert!(body.contains("<h1 class=\"section\"><span class=\"num\">2</span> Two</h1>"));
    }

    #[test]
    fn the_reading_template_breaks_no_section_and_numbers_nothing() {
        let options = folio();
        let markdown = "# One\n\ntext\n\n# Two";
        let outline = outline_of(markdown, &options);
        let body = render_body(markdown, &options, &BTreeMap::new(), &outline);
        assert!(!body.contains("class=\"section\""));
        assert!(!body.contains("class=\"num\""));
    }

    #[test]
    fn the_contents_counts_its_pages_and_lists_every_heading() {
        let options = report();
        let markdown = "# One\n## A\n# Two\n## B";
        let outline = outline_of(markdown, &options);
        let contents = contents(&outline, &options, None);
        assert_eq!(contents.pages, 1);
        assert!(contents.html.contains("One"));
        assert!(contents.html.contains("Two"));
        assert!(contents.html.contains("class=\"toc after-cover\""));
    }

    #[test]
    fn the_contents_reserves_the_number_column_before_it_knows_the_numbers() {
        let options = report();
        let outline = outline_of("# One\n## A", &options);
        let unnumbered = contents(&outline, &options, None);
        let numbered = contents(&outline, &options, Some(&[Some(3), Some(4)]));
        assert!(unnumbered.html.contains("—"));
        assert!(numbered.html.contains(">3<"));
        assert_eq!(
            unnumbered.pages, numbered.pages,
            "the block takes the same room either way"
        );
    }

    #[test]
    fn a_long_contents_stops_at_three_pages_and_says_so() {
        let options = report();
        let mut markdown = String::new();
        for index in 0..400 {
            markdown.push_str(&format!("# Section {index}\n\ntext\n\n"));
        }
        let outline = outline_of(&markdown, &options);
        let contents = contents(&outline, &options, None);
        assert_eq!(contents.pages, 3);
        assert!(contents.html.contains("… e mais"), "the remainder is named");
    }

    #[test]
    fn the_body_starts_a_page_when_a_cover_or_contents_comes_before_it() {
        let options = report();
        let with = assemble(
            Some("<section class=\"cover\"></section>"),
            None,
            "body",
            &options,
        );
        assert!(with.contains("<main class=\"doc-body break\">"));
        let without = assemble(None, None, "body", &folio());
        assert!(without.contains("<main class=\"doc-body\">"));
    }
}
