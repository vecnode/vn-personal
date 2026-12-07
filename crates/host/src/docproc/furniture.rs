//! The page furniture: the header, the rule under it and the footer, drawn after layout.
//!
//! The layout engine has no running elements and its own page counter prints the English
//! words "Page N of M", so the furniture is drawn here instead: at the margin the template
//! reserved for it, in the font the body text actually used, with the number the body
//! counts to. A page that cannot be furnished (no font, no room) is left alone rather than
//! drawn over its text.

use printpdf::{
    Color, FontId, Line, LinePoint, Op, ParsedFont, PdfDocument, Point, Pt, Rgb, TextMatrix, shape_line,
    show_placed_glyphs,
};
use vnp_core::docproc::{ConvertOptions, Field, hex_rgb};

use super::outline::{Heading, Meta, Outline};

/// Where the body starts, and the first-level section each page belongs to.
#[derive(Debug, Clone)]
pub(super) struct PagePlan {
    /// The first body page, zero-based, in the finished document.
    body_start: usize,
    /// Every page of the finished document.
    total: usize,
    /// The section every page is in, by page index.
    sections: Vec<Option<String>>,
    /// Whether the body is numbered from one instead of from the document's first page.
    from_one: bool,
}

impl PagePlan {
    /// Build the plan from the headings and the page each one landed on.
    ///
    /// `pages` holds the finished page index of every heading, in document order; a heading
    /// the layout could not find is `None` and simply starts no section.
    pub(super) fn new(
        total: usize,
        body_start: usize,
        outline: &Outline,
        pages: &[Option<usize>],
        from_one: bool,
    ) -> Self {
        let mut sections = vec![None; total];
        let mut current: Option<String> = None;
        let mut next = 0_usize;
        for (page, section) in sections.iter_mut().enumerate() {
            while next < outline.headings.len() {
                match pages.get(next).copied().flatten() {
                    Some(at) if at <= page => {
                        let heading: &Heading = &outline.headings[next];
                        if heading.level == 1 {
                            current = Some(heading.text.clone());
                        }
                        next += 1;
                    }
                    None => next += 1,
                    _ => break,
                }
            }
            if page >= body_start {
                *section = current.clone();
            }
        }
        Self {
            body_start,
            total,
            sections,
            from_one,
        }
    }

    /// The number printed on a page.
    fn number(&self, page: usize) -> usize {
        if self.from_one {
            page.saturating_sub(self.body_start) + 1
        } else {
            page + 1
        }
    }

    /// How many body pages there are.
    fn body_total(&self) -> usize {
        self.total.saturating_sub(self.body_start)
    }
}

/// Draw the header and the footer on every body page.
///
/// Returns the number of pages that could not be furnished because the document had no
/// embedded font to draw with; the caller adds it to the PDF's warning count.
pub(super) fn draw(
    document: &mut PdfDocument,
    options: &ConvertOptions,
    meta: &Meta,
    title: &str,
    plan: &PagePlan,
) -> usize {
    let spec = options.template.spec();
    let (width_mm, height_mm) = options.paper.millimetres();
    let mm = |value: f32| value * 72.0 / 25.4;
    let page_width = mm(width_mm);
    let page_height = mm(height_mm);
    let margin = f32::from(options.margin_mm);
    let left = mm(margin);
    let right = page_width - mm(margin);
    let header_size = f32::from(options.font_size) * spec.typeface.eyebrow;
    let header_y = page_height - mm((margin - 5.0).max(6.0));
    let footer_y = mm((margin - 14.0).max(6.0));
    let muted = hex_rgb(spec.palette.muted).unwrap_or((0.35, 0.35, 0.33));
    let rule = hex_rgb(spec.palette.rule).unwrap_or((0.85, 0.85, 0.82));

    // The font the body text used, taken from the words the engine placed. A furniture
    // font of our own would be embedded a second time for a few hundred glyphs.
    let boxes = document.extract_text_boxes();
    let font_id = boxes
        .iter()
        .skip(plan.body_start)
        .flat_map(|page| page.lines.iter())
        .flat_map(|line| line.words.iter())
        .find_map(|word| word.font.clone());
    let Some(font_id) = font_id else {
        return plan.body_total();
    };
    let Some(font) = document.resources.fonts.map.get(&font_id) else {
        return plan.body_total();
    };
    let font = &font.parsed_font;

    for index in plan.body_start..document.pages.len() {
        let printed = plan.number(index);
        let total = plan.body_total();
        let section = plan
            .sections
            .get(index)
            .and_then(Option::as_deref)
            .unwrap_or(title);
        let field = |field: Field| -> Option<String> {
            match field {
                Field::None => None,
                Field::Title => Some(title.to_owned()),
                Field::Section => Some(section.to_owned()),
                Field::Page if options.page_numbers => Some(format!("{printed} / {total}")),
                Field::Page => None,
                Field::Pages if options.page_numbers => Some(total.to_string()),
                Field::Pages => None,
                Field::Author => meta.author.clone(),
                Field::Date => meta.date.clone(),
            }
        };
        let mut ops = vec![Op::SaveGraphicsState];
        let both_headers = spec.furniture.header[0] != Field::None && spec.furniture.header[1] != Field::None;
        let room = (right - left) / if both_headers { 2.0 } else { 1.0 } - 8.0;
        if let Some(text) = field(spec.furniture.header[0]) {
            let text = fit(font, &clean(&text), header_size, room.max(20.0));
            ops.extend(text_ops(
                &font_id,
                font,
                &text,
                header_size,
                left,
                header_y,
                muted,
            ));
        }
        if let Some(text) = field(spec.furniture.header[1]) {
            let text = fit(font, &clean(&text), header_size, room.max(20.0));
            let width = measure(font, &text, header_size);
            ops.extend(text_ops(
                &font_id,
                font,
                &text,
                header_size,
                right - width,
                header_y,
                muted,
            ));
        }
        if spec.furniture.header_rule {
            ops.extend(rule_ops(left, right, header_y - 3.0, rule));
        }

        if spec.furniture.header[0] == Field::None
            && spec.furniture.header[1] == Field::None
            && !spec.furniture.header_rule
        {
            // No header, so the page needs no save and restore around nothing.
            ops.clear();
        }

        let centred = spec.furniture.centre_page_number
            && spec.furniture.footer[0] == Field::None
            && spec.furniture.footer[1] == Field::Page;
        if let Some(text) = field(spec.furniture.footer[0]) {
            let text = fit(font, &clean(&text), header_size, right - left);
            ops.extend(text_ops(
                &font_id,
                font,
                &text,
                header_size,
                left,
                footer_y,
                muted,
            ));
        }
        if let Some(text) = field(spec.furniture.footer[1]) {
            let text = fit(font, &clean(&text), header_size, right - left);
            let width = measure(font, &text, header_size);
            let x = if centred {
                (page_width - width) / 2.0
            } else {
                right - width
            };
            ops.extend(text_ops(&font_id, font, &text, header_size, x, footer_y, muted));
        }
        if !ops.is_empty() {
            ops.push(Op::RestoreGraphicsState);
        }
        if let Some(page) = document.pages.get_mut(index) {
            page.ops.extend(ops);
        }
    }
    0
}

/// The ops that draw one line of text.
fn text_ops(
    font_id: &FontId,
    font: &ParsedFont,
    text: &str,
    size: f32,
    x: f32,
    y: f32,
    colour: (f32, f32, f32),
) -> Vec<Op> {
    if text.is_empty() || !size.is_finite() || size <= 0.0 {
        return Vec::new();
    }
    let Ok(line) = shape_line(font, text, Pt(size)) else {
        return Vec::new();
    };
    let mut ops = vec![
        Op::StartTextSection,
        Op::SetFillColor {
            col: Color::Rgb(Rgb::new(colour.0, colour.1, colour.2, None)),
        },
        Op::SetTextMatrix {
            matrix: TextMatrix::Translate(Pt(x), Pt(y)),
        },
    ];
    ops.extend(show_placed_glyphs(
        &[(font_id.clone(), font.as_azul())],
        Pt(size),
        &line.glyphs,
        None,
    ));
    ops.push(Op::EndTextSection);
    ops
}

/// The ops that draw a hairline.
fn rule_ops(from: f32, to: f32, y: f32, colour: (f32, f32, f32)) -> Vec<Op> {
    vec![
        Op::SetOutlineColor {
            col: Color::Rgb(Rgb::new(colour.0, colour.1, colour.2, None)),
        },
        Op::SetOutlineThickness { pt: Pt(0.5) },
        Op::DrawLine {
            line: Line {
                points: vec![
                    LinePoint {
                        p: Point {
                            x: Pt(from),
                            y: Pt(y),
                        },
                        bezier: false,
                    },
                    LinePoint {
                        p: Point { x: Pt(to), y: Pt(y) },
                        bezier: false,
                    },
                ],
                is_closed: false,
            },
        },
    ]
}

/// How wide a line of text is, in points.
fn measure(font: &ParsedFont, text: &str, size: f32) -> f32 {
    shape_line(font, text, Pt(size)).map_or(0.0, |line| line.width.0)
}

/// Cut a line until it fits the room the furniture gives it.
fn fit(font: &ParsedFont, text: &str, size: f32, max_width: f32) -> String {
    if text.is_empty() || measure(font, text, size) <= max_width {
        return text.to_owned();
    }
    let mut characters: Vec<char> = text.chars().collect();
    while characters.len() > 1 {
        characters.pop();
        let mut candidate: String = characters.iter().collect();
        candidate.push('…');
        if measure(font, &candidate, size) <= max_width {
            return candidate;
        }
    }
    String::new()
}

/// A single line of text: the furniture has no room for a second one.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for character in text.chars() {
        if character.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(character);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> PagePlan {
        PagePlan {
            body_start: 2,
            total: 5,
            sections: vec![
                None,
                None,
                Some("One".to_owned()),
                Some("One".to_owned()),
                Some("Two".to_owned()),
            ],
            from_one: true,
        }
    }

    #[test]
    fn a_body_number_starts_at_one_after_the_cover_and_contents() {
        let plan = plan();
        assert_eq!(plan.number(2), 1);
        assert_eq!(plan.number(4), 3);
        assert_eq!(plan.body_total(), 3);
    }

    #[test]
    fn the_section_of_a_page_is_the_last_heading_at_or_before_it() {
        let outline = Outline {
            headings: vec![
                Heading {
                    level: 1,
                    text: "One".to_owned(),
                    number: "1".to_owned(),
                },
                Heading {
                    level: 1,
                    text: "Two".to_owned(),
                    number: "2".to_owned(),
                },
            ],
        };
        let plan = PagePlan::new(4, 1, &outline, &[Some(1), Some(3)], true);
        assert_eq!(plan.sections[1].as_deref(), Some("One"));
        assert_eq!(plan.sections[2].as_deref(), Some("One"));
        assert_eq!(plan.sections[3].as_deref(), Some("Two"));
    }

    #[test]
    fn a_line_of_text_is_cleaned_and_measured() {
        assert_eq!(clean("a\n  b\tc "), "a b c");
        assert_eq!(clean("   "), "");
    }
}
