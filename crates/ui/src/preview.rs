//! The page preview: the engine's own layout, drawn.
//!
//! The third column used to be a drawing of a page — words at guessed positions, a footer
//! with a number that was not the page's. It is now [`lay_out`]'s output for a specimen
//! document, drawn run by run, so a control that changes the layout changes the preview by
//! construction and there is no second renderer to drift away from the first.
//!
//! The layout is computed in points and drawn at whatever width the card gives it, because
//! the engine is unit-free: a page is a width, a margin and a measure, and a thumbnail is the
//! same page at a smaller factor. Only the glyphs are rasterised at the drawn size, which is
//! the one thing a vector layout cannot carry.

use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Stroke, Vec2};

use vnp_core::docproc::ConvertOptions;
use vnp_core::docproc::layout::{Face, Frame, Furniture, Metrics, Page, furnish, layout as lay_out};
use vnp_core::docproc::model::Block;
use vnp_core::docproc::specimen;

use crate::fonts;

/// The pages a conversion would produce for the specimen document.
///
/// The contents page is the reason this is more than one call: its rows name the pages the
/// body's headings landed on, so the body is laid out once to find them, and the whole
/// document — front matter, contents, body — is laid out again so the page numbers are the
/// ones a reader would turn to.
#[must_use]
pub fn pages(ctx: &egui::Context, options: &ConvertOptions) -> Vec<Page> {
    let frame = options.layout_frame();
    let scale = options.layout_scale();
    let palette = options.layout_palette();
    let faces = Faces { ctx };
    let specimen = specimen::Specimen::of(&options.title, &options.author, &options.flow);
    let body = lay_out(&specimen.body, &frame, &scale, &palette, &faces);

    let mut front = specimen.front;
    let rows = body.contents(options.flow.contents_depth.max(1));
    let wants_contents = options.flow.contents && !rows.is_empty();
    if wants_contents {
        front.push(Block::Contents {
            rows: rows
                .iter()
                .map(|(title, page)| (title.clone(), Some(*page)))
                .collect(),
        });
    }
    // A title block shares the first page with the prose; a cover and a contents own pages.
    let front_pages = if front.is_empty() {
        0
    } else {
        match front.last() {
            Some(Block::Title { .. }) => 0,
            _ => lay_out(&front, &frame, &scale, &palette, &faces).len(),
        }
    };
    // The contents prints the pages a reader turns to, which is the body's own number plus
    // whatever the front matter took — unless the body is numbered from one.
    if front_pages > 0
        && !options.flow.body_starts_at_one
        && let Some(Block::Contents { rows }) = front.last_mut()
    {
        for (_, page) in rows.iter_mut() {
            if let Some(page) = page {
                *page += front_pages;
            }
        }
    }

    let mut document = front;
    if front_pages > 0 {
        document.push(Block::PageBreak);
    }
    document.extend(specimen.body);
    let mut laid = lay_out(&document, &frame, &scale, &palette, &faces);
    if options.page_numbers || options.running_header {
        let furniture = Furniture {
            first: front_pages,
            restarts: options.flow.body_starts_at_one,
            header: options.running_header.then_some(specimen.title.as_str()),
            numbers: options.page_numbers,
            total: options.page_number_total,
        };
        furnish(&mut laid, &frame, &scale, &palette, &faces, &furniture);
    }
    if !options.clickable_links {
        for page in &mut laid.pages {
            page.links.clear();
        }
    }
    laid.pages
}

/// Draw one laid-out page into `rect`.
///
/// `rect` is the page: its width is the paper's, so the factor between the two is the whole
/// of the scaling, and every run keeps the position the engine gave it.
pub fn draw(painter: &Painter, rect: Rect, page: &Page, frame: &Frame) {
    let factor = rect.width() / frame.width;
    painter.rect_filled(rect, 2.0, Color32::WHITE);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, Color32::from_rgb(0xcf, 0xd6, 0xe0)),
        egui::StrokeKind::Inside,
    );
    for fill in &page.fills {
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(
                    rect.left() + fill.rect.x * factor,
                    rect.top() + fill.rect.y * factor,
                ),
                Vec2::new(fill.rect.width * factor, fill.rect.height * factor),
            ),
            0.0,
            colour(fill.colour),
        );
    }
    for rule in &page.rules {
        let y = rect.top() + rule.y * factor;
        painter.line_segment(
            [
                Pos2::new(rect.left() + rule.from * factor, y),
                Pos2::new(rect.left() + rule.to * factor, y),
            ],
            Stroke::new((rule.thickness * factor).max(0.5), colour(rule.colour)),
        );
    }
    for run in &page.runs {
        let size = run.size * factor;
        if size < 1.5 {
            continue;
        }
        // `Placed::y` is the baseline, and a text box is aligned by its bottom: the
        // descender is what sits between the two, and 0.22 of the size is the Inter
        // descender to within a rounding error.
        painter.text(
            Pos2::new(
                rect.left() + run.x * factor,
                rect.top() + run.y * factor + size * 0.22,
            ),
            Align2::LEFT_BOTTOM,
            &run.text,
            FontId::new(size, family(run.face)),
            colour(run.colour),
        );
    }
}

/// The font family a face is drawn in.
fn family(face: Face) -> FontFamily {
    match face {
        Face::Regular => FontFamily::Proportional,
        Face::Semibold => fonts::semibold(),
        Face::Mono => FontFamily::Monospace,
    }
}

/// A layout colour as a pixel colour.
fn colour(value: vnp_core::docproc::layout::Colour) -> Color32 {
    Color32::from_rgb(
        (value.red * 255.0).round().clamp(0.0, 255.0) as u8,
        (value.green * 255.0).round().clamp(0.0, 255.0) as u8,
        (value.blue * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// What the layout needs to know about a face, measured by the window's own fonts.
struct Faces<'a> {
    ctx: &'a egui::Context,
}

impl Metrics for Faces<'_> {
    fn advance(&self, face: Face, size: f32, text: &str) -> f32 {
        let font = FontId::new(size, family(face));
        self.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.to_owned(), font, Color32::BLACK)
                .size()
                .x
        })
    }

    fn ascent(&self, _face: Face, size: f32) -> f32 {
        size * 0.8
    }

    fn descent(&self, _face: Face, size: f32) -> f32 {
        -size * 0.2
    }

    fn line_gap(&self, _face: Face, _size: f32) -> f32 {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vnp_core::docproc::{Template, TextAlign};

    /// A context with the suite's fonts installed and one pass behind it.
    ///
    /// egui builds its font atlas on the first pass, so a layout asked for before there has
    /// been one has nothing to measure with.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut output = ctx.run_pass(egui::RawInput::default(), |_| {});
        // The pass builds a font atlas and hands it back as a texture delta; nothing draws
        // it here, and dropping a delta unapplied is a panic inside epaint.
        output.textures_delta.clear();
        ctx
    }

    fn options(template: Template) -> ConvertOptions {
        ConvertOptions::for_template(template)
    }

    #[test]
    fn the_report_template_previews_a_cover_a_contents_and_a_body() {
        let ctx = context();
        let pages = pages(&ctx, &options(Template::Report));
        assert_eq!(pages.len(), 3, "cover, contents, body");
        assert!(!pages[0].runs.is_empty(), "the cover carries its title");
        assert!(!pages[1].runs.is_empty(), "the contents page carries its rows");
        assert!(
            !pages[2].headings.is_empty(),
            "the body carries the headings the contents names"
        );
    }

    #[test]
    fn the_reading_template_has_no_cover_and_starts_on_the_title_block() {
        let ctx = context();
        let pages = pages(&ctx, &options(Template::Folio));
        assert_eq!(pages.len(), 1, "one page, no cover and no contents");
        assert!(!pages[0].headings.is_empty());
    }

    #[test]
    fn turning_the_cover_and_the_contents_off_leaves_the_body() {
        let ctx = context();
        let mut report = options(Template::Report);
        report.flow.cover = false;
        report.flow.contents = false;
        // The front matter becomes a title block that shares the first page, but the report
        // still starts every section on a new page, so the body takes the second one.
        assert_eq!(pages(&ctx, &report).len(), 2);
        // With the section break off as well it is one page: the title block, a rule, the
        // prose — which is the reading template's own shape.
        report.flow.section_break = false;
        assert_eq!(pages(&ctx, &report).len(), 1);
    }

    #[test]
    fn centring_moves_the_body_lines_and_leaving_it_alone_does_not() {
        let ctx = context();
        let left = options(Template::Report);
        let mut centred = left.clone();
        centred.align = TextAlign::Center;
        let indent = |pages: &[Page]| {
            pages
                .last()
                .map_or(0.0, |page| page.runs.iter().map(|run| run.x).sum())
        };
        let plain = indent(&pages(&ctx, &left));
        let shifted = indent(&pages(&ctx, &centred));
        assert!(
            shifted > plain,
            "centring must push the body inwards: {shifted} vs {plain}"
        );
    }

    #[test]
    fn the_running_header_and_the_total_reach_the_preview() {
        let ctx = context();
        let mut options = options(Template::Report);
        options.title = "Relatório Anual".to_owned();
        options.running_header = true;
        options.page_number_total = true;
        let pages = pages(&ctx, &options);
        let body = pages.last().expect("a body page");
        let text: Vec<&str> = body.runs.iter().map(|run| run.text.as_str()).collect();
        assert!(text.contains(&"Relatório Anual"), "{text:?}");
        assert!(
            text.iter().any(|run| run.contains(" de ")),
            "the footer names the total: {text:?}"
        );
    }

    #[test]
    fn the_item_gap_changes_the_page_without_changing_the_heading() {
        let ctx = context();
        // The page number sits at a fixed height near the foot, so it would be the lowest
        // run on both pages and hide the difference the gap makes.
        let mut tight = options(Template::Folio);
        tight.page_numbers = false;
        let mut loose = tight.clone();
        loose.item_gap_pt = 12;
        let bottom = |pages: &[Page]| {
            pages.first().map_or(0.0, |page| {
                page.runs.iter().map(|run| run.y).fold(0.0_f32, f32::max)
            })
        };
        assert!(
            bottom(&pages(&ctx, &loose)) > bottom(&pages(&ctx, &tight)),
            "a wider item gap pushes the page's content down"
        );
    }
}
