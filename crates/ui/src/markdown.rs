//! Drawing a parsed answer.
//!
//! The other half of [`vnp_chat::markdown`]: that module turns the text into blocks, this
//! one turns each block into the widget that fits it. Nothing here parses Markdown and
//! nothing there knows what a font is, so the two can be tested apart — and the page reads
//! as a list of blocks rather than as a parser with a paint call in the middle.
//!
//! A block is drawn at the page's measure, not at the window's: a paragraph of prose is
//! readable at about eighty characters, a table is not capped, and a code block keeps its
//! lines. The colours come from the suite's palette, so the answer follows the theme the
//! rest of the window follows.

use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Label, Layout, Margin, Rect, RichText, Stroke,
    TextFormat, Ui,
};
use vnp_chat::markdown::{Align as MarkdownAlign, Block, ListItem, Span, Style};

use crate::fonts;
use crate::theme;
use crate::widgets::{self, ButtonKind};

/// The size a level-1 heading is set at, stepping down to body text at level 4.
fn heading_size(level: u8) -> f32 {
    match level {
        1 => 20.0,
        2 => 17.0,
        3 => 15.0,
        4 => 13.5,
        5 => 12.5,
        _ => 12.0,
    }
}

/// The space a block wants above it, so a heading does not sit on the paragraph before it
/// and two paragraphs do not run together.
fn gap_before(block: &Block) -> f32 {
    match block {
        Block::Heading { .. } => 16.0,
        Block::Rule => 12.0,
        Block::Code { .. } | Block::Quote(_) | Block::Table { .. } => 10.0,
        _ => 8.0,
    }
}

/// Draw a parsed answer: the entry point every page uses.
pub fn document(ui: &mut Ui, blocks: &[Block]) {
    let palette = theme::palette(ui.ctx());
    draw_blocks(ui, blocks, palette.text);
}

/// Draw the blocks, one under another, in one text colour.
fn draw_blocks(ui: &mut Ui, blocks: &[Block], colour: Color32) {
    let palette = theme::palette(ui.ctx());
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            ui.add_space(gap_before(block));
        }
        draw_block(ui, block, colour, &palette);
    }
}

fn draw_block(ui: &mut Ui, block: &Block, colour: Color32, palette: &theme::Palette) {
    match block {
        Block::Paragraph(spans) => paragraph(ui, spans, theme::BODY, colour, false, palette),
        Block::Heading { level, spans } => {
            paragraph(ui, spans, heading_size(*level), palette.text, true, palette);
        }
        Block::Code { language, text } => code(ui, language.as_deref(), text, palette),
        Block::Quote(inner) => quote(ui, inner, palette),
        Block::List {
            ordered,
            start,
            items,
        } => list(ui, *ordered, *start, items, colour, palette),
        Block::Table { align, head, rows } => table(ui, align, head, rows, palette),
        Block::Rule => {
            let (rect, _) =
                ui.allocate_exact_size(egui::Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, palette.border);
        }
    }
}

/// A paragraph of inline runs, wrapped at the page's measure.
fn paragraph(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    colour: Color32,
    strong: bool,
    palette: &theme::Palette,
) {
    if spans.iter().all(|span| span.text.trim().is_empty()) {
        return;
    }
    let job = inline_job(spans, size, colour, strong, ui.available_width(), palette);
    ui.add(Label::new(job).selectable(true).wrap());
}

/// A code block: its language, a copy button, and the code in the monospaced face.
fn code(ui: &mut Ui, language: Option<&str>, text: &str, palette: &theme::Palette) {
    egui::Frame::new()
        .fill(palette.surface_2)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(theme::radius())
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            // The block takes the transcript's width rather than hugging the longest line:
            // a code block that changes width from answer to answer reads as a layout bug.
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(language.unwrap_or("código"))
                        .size(theme::MICRO)
                        .monospace()
                        .color(palette.text_4),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    copy_button(ui, text);
                });
            });
            ui.add_space(4.0);
            let mut job = egui::text::LayoutJob::single_section(
                text.to_owned(),
                TextFormat {
                    font_id: FontId::new(theme::MONO + 0.5, FontFamily::Monospace),
                    color: palette.text_2,
                    line_height: Some((theme::MONO + 0.5) * 1.6),
                    ..Default::default()
                },
            );
            job.wrap.max_width = ui.available_width().max(120.0);
            ui.add(Label::new(job).selectable(true));
        });
}

/// `copiar` for a moment after the click, so the person knows the code left the page.
fn copy_button(ui: &mut Ui, text: &str) {
    let id = ui.make_persistent_id(("vn-code-copy", text));
    let now = ui.input(|input| input.time);
    let copied = ui
        .ctx()
        .data(|data| data.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 1.5);
    let label = if copied { "copiado" } else { "copiar" };
    if widgets::button_with(ui, ButtonKind::Ghost, None, label, true).clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.ctx().data_mut(|data| data.insert_temp(id, now));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1600));
    }
}

/// A block quote: an indent and a rule, with the quoted blocks a step quieter.
fn quote(ui: &mut Ui, blocks: &[Block], palette: &theme::Palette) {
    let inner = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.indent("vn-quote", |ui| {
                draw_blocks(ui, blocks, palette.text_3);
            });
        })
        .response
        .rect;
    // The rule sits between the page edge and the indented text. It is drawn after the
    // content because only then is its height known — and it is a rule, not a box: a quote
    // should not look like a card.
    let bar = Rect::from_min_max(
        egui::pos2(inner.left() - 9.0, inner.top()),
        egui::pos2(inner.left() - 7.0, inner.bottom()),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(1), palette.border_2);
}

/// A list: a marker in a fixed gutter, the item's own blocks beside it.
fn list(
    ui: &mut Ui,
    ordered: bool,
    start: u64,
    items: &[ListItem],
    colour: Color32,
    palette: &theme::Palette,
) {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            ui.add_space(4.0);
        }
        ui.horizontal_top(|ui| {
            let marker = if ordered {
                format!("{}.", start.saturating_add(index as u64))
            } else {
                "•".to_owned()
            };
            ui.add_sized(
                [22.0, 18.0],
                Label::new(
                    RichText::new(marker)
                        .size(theme::BODY_SMALL)
                        .monospace()
                        .color(palette.text_3),
                ),
            );
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width().max(80.0));
                draw_blocks(ui, &item.blocks, colour);
            });
        });
    }
}

/// A table, one grid, the header in semibold.
fn table(
    ui: &mut Ui,
    align: &[MarkdownAlign],
    head: &[Vec<Span>],
    rows: &[Vec<Vec<Span>>],
    palette: &theme::Palette,
) {
    let columns = head
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);
    let available = ui.available_width().max(160.0);
    let gaps = 14.0 * columns.saturating_sub(1) as f32;
    let cell_width = ((available - gaps - 24.0) / columns as f32).max(56.0);
    egui::Frame::new()
        .fill(palette.surface_2)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(theme::radius_small())
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            egui::Grid::new(ui.next_auto_id())
                .num_columns(columns)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for (index, span) in head.iter().enumerate() {
                        cell(
                            ui,
                            span,
                            cell_width,
                            align.get(index).copied().unwrap_or_default(),
                            palette,
                            true,
                        );
                    }
                    ui.end_row();
                    for row in rows {
                        for index in 0..columns {
                            match row.get(index) {
                                Some(spans) => cell(
                                    ui,
                                    spans,
                                    cell_width,
                                    align.get(index).copied().unwrap_or_default(),
                                    palette,
                                    false,
                                ),
                                None => {
                                    ui.label("");
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

/// One table cell, wrapped to the column's share of the width and aligned as its column
/// asked. Every cell keeps the column's width so a short cell cannot pull a column narrow
/// and make the table jump from row to row.
fn cell(
    ui: &mut Ui,
    spans: &[Span],
    width: f32,
    align: MarkdownAlign,
    palette: &theme::Palette,
    strong: bool,
) {
    let lateral = match align {
        MarkdownAlign::Left => Align::Min,
        MarkdownAlign::Center => Align::Center,
        MarkdownAlign::Right => Align::Max,
    };
    ui.with_layout(Layout::top_down(lateral), |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        let job = inline_job(spans, theme::BODY_SMALL, palette.text, strong, width, palette);
        ui.add(Label::new(job).selectable(true).wrap());
    });
}

/// The inline runs as one job: no widget per run, so a sentence still wraps as a sentence.
fn inline_job(
    spans: &[Span],
    size: f32,
    colour: Color32,
    strong: bool,
    width: f32,
    palette: &theme::Palette,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width.max(80.0);
    for span in spans {
        job.append(&span.text, 0.0, text_format(span, size, colour, strong, palette));
    }
    job
}

/// How one run is drawn: the font its style asks for, and the colours an inline code span
/// or a link needs to be recognisable without a legend.
fn text_format(
    span: &Span,
    size: f32,
    colour: Color32,
    strong: bool,
    palette: &theme::Palette,
) -> TextFormat {
    let style: &Style = &span.style;
    let font = if style.code {
        FontId::new((size - 0.5).max(9.0), FontFamily::Monospace)
    } else if style.strong || strong {
        FontId::new(size, fonts::semibold())
    } else {
        FontId::proportional(size)
    };
    let mut colour = colour;
    let mut background = Color32::TRANSPARENT;
    if style.code {
        colour = palette.text_2;
        background = palette.surface_3;
    }
    let (underline, strikethrough) = if style.link.is_some() {
        colour = palette.accent;
        (Stroke::new(1.0, palette.accent), Stroke::NONE)
    } else if style.strikethrough {
        (Stroke::NONE, Stroke::new(1.0, palette.text_3))
    } else {
        (Stroke::NONE, Stroke::NONE)
    };
    TextFormat {
        font_id: font,
        color: colour,
        background,
        italics: style.emphasis,
        underline,
        strikethrough,
        line_height: Some(size * 1.55),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput, Rect as EguiRect, Vec2};

    fn render(answer: &str) -> Vec<std::sync::Arc<egui::Galley>> {
        let blocks = vnp_chat::markdown::parse(answer);
        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(EguiRect::from_min_size(egui::Pos2::ZERO, Vec2::new(640.0, 900.0))),
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            document(ui, &blocks);
        });
        // A test has no painter to upload them to, and epaint asserts that a delta is
        // either applied or cleared rather than silently dropped.
        output.textures_delta.clear();
        let mut galleys = Vec::new();
        for clipped in output.shapes {
            collect(clipped.shape, &mut galleys);
        }
        galleys
    }

    fn collect(shape: egui::Shape, out: &mut Vec<std::sync::Arc<egui::Galley>>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn a_fenced_answer_is_drawn_as_monospace_and_shows_no_backticks() {
        let galleys = render(
            "Let me search:\n\n```shell\nmcp-github-search query=\"Rust virus malware\" depth=10\n```",
        );
        let code = galleys
            .iter()
            .find(|galley| galley.job.text.contains("mcp-github-search"))
            .expect("the command was laid out");
        assert!(
            code.job
                .sections
                .iter()
                .all(|section| section.format.font_id.family == FontFamily::Monospace),
            "the command was not set in the monospaced face: {:?}",
            code.job.sections
        );
        assert!(
            galleys.iter().all(|galley| !galley.job.text.contains("```")),
            "a fence survived into the page"
        );
    }

    #[test]
    fn a_paragraph_is_still_one_galley_with_its_styles_inside() {
        let galleys = render("A **bold** word and `code` and a [link](https://example.com).");
        let paragraph = galleys
            .iter()
            .find(|galley| galley.job.text.contains("bold"))
            .expect("the paragraph was laid out");
        let bold = paragraph
            .job
            .sections
            .iter()
            .find(|section| section.format.font_id.family == fonts::semibold())
            .expect("a semibold run");
        assert!(paragraph.job.text.contains("bold"), "{:?}", paragraph.job.text);
        assert_eq!(bold.format.font_id.size, theme::BODY);
    }

    #[test]
    fn a_list_marker_is_drawn_beside_its_item() {
        let galleys = render("- one\n- two\n");
        assert!(
            galleys.iter().any(|galley| galley.job.text.trim() == "•"),
            "the bullet was not drawn: {:?}",
            galleys.iter().map(|g| g.job.text.clone()).collect::<Vec<_>>()
        );
        assert!(galleys.iter().any(|galley| galley.job.text.contains("one")));
    }
}
