//! The model's answer as blocks, not as the bytes it typed.
//!
//! An answer arrives as Markdown: a fenced command, a list, a table, a sentence with
//! `inline code` in it. The page cannot draw that — an egui label is one run of one style —
//! so the text is parsed here into a small block tree, and the page turns each block into
//! the widget that fits it. Parsing is pure, which is why it lives in this crate rather
//! than in the page: the tree can be built in a test with no window, and a second front end
//! would draw the same answer from the same values.
//!
//! The subset is the one an answer actually uses: paragraphs, ATX headings, fenced and
//! indented code, block quotes, ordered and unordered lists (nested), GFM tables, rules,
//! and the inline styles — strong, emphasis, strikethrough, code and links. Raw HTML is
//! shown as source in a code block; it is never interpreted, because an answer is not a
//! program.
//!
//! An unclosed fence is deliberately *not* an error: while a turn is streaming, the last
//! block is usually a fence whose closing line has not arrived yet, and CommonMark reads it
//! as a code block running to the end of the input — which is exactly what the person is
//! watching.

use pulldown_cmark::{
    Alignment as MarkdownAlignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

/// How a table column is aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// The document did not ask for anything in particular.
    #[default]
    Left,
    /// Centred.
    Center,
    /// Right-aligned, which is what a column of numbers wants.
    Right,
}

/// The inline styling a run of text carries.
///
/// The flags are independent because Markdown nests: `**`code`**` is strong *and* code, and
/// a link can contain emphasis. A single "kind" would have to lie about one of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    /// Strong emphasis (`**bold**`).
    pub strong: bool,
    /// Emphasis (`*italic*`).
    pub emphasis: bool,
    /// An inline code span (`` `x` ``), which is drawn in the monospaced face.
    pub code: bool,
    /// Strikethrough (`~~x~~`).
    pub strikethrough: bool,
    /// The address a link points at, when the run is inside one.
    pub link: Option<String>,
}

/// One run of inline text and the style it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The text itself, with its Markdown markers already removed.
    pub text: String,
    /// How it is drawn.
    pub style: Style,
}

/// One item of a list: its blocks, which may include a nested list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    /// What the item says.
    pub blocks: Vec<Block>,
}

/// One block of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// A paragraph of inline runs.
    Paragraph(Vec<Span>),
    /// A heading, with its level (`1` to `6`).
    Heading {
        /// The heading's level, as the number of `#` marks.
        level: u8,
        /// Its text.
        spans: Vec<Span>,
    },
    /// A code block: a fenced one keeps the language its info string named.
    Code {
        /// The language after the opening fence, when there was one.
        language: Option<String>,
        /// The code, with the final newline the fence leaves behind removed.
        text: String,
    },
    /// A block quote and what it contains.
    Quote(Vec<Block>),
    /// A list, ordered or not, with its items.
    List {
        /// Whether the list is numbered.
        ordered: bool,
        /// The first number of an ordered list.
        start: u64,
        /// The items, in order.
        items: Vec<ListItem>,
    },
    /// A GFM table: one header row and the body rows.
    Table {
        /// The alignment of each column.
        align: Vec<Align>,
        /// The header cells.
        head: Vec<Vec<Span>>,
        /// The body rows.
        rows: Vec<Vec<Vec<Span>>>,
    },
    /// A horizontal rule.
    Rule,
}

/// Parse an answer into blocks.
///
/// Never fails: an input that is not Markdown at all is one paragraph, and an input that
/// ends inside a fence is a code block that runs to the end — both are things a streaming
/// answer produces on the way to being complete.
#[must_use]
pub fn parse(text: &str) -> Vec<Block> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_GFM);

    let mut events = Parser::new_ext(text, options);
    let mut blocks = Vec::new();
    while let Some(event) = events.next() {
        if let Some(block) = parse_block(&mut events, event) {
            blocks.push(block);
        }
    }
    blocks
}

/// The plain text of the blocks, which is what a copy button and a test read.
#[must_use]
pub fn plain_text(blocks: &[Block]) -> String {
    let mut out = String::new();
    write_blocks(blocks, &mut out);
    out.trim_end().to_owned()
}

fn write_blocks(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) => write_spans(spans, out),
            Block::Heading { spans, .. } => write_spans(spans, out),
            Block::Code { text, .. } => out.push_str(text),
            Block::Quote(inner) => write_blocks(inner, out),
            Block::List { items, .. } => {
                for item in items {
                    write_blocks(&item.blocks, out);
                    out.push('\n');
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head {
                    write_spans(cell, out);
                    out.push('\t');
                }
                out.push('\n');
                for row in rows {
                    for cell in row {
                        write_spans(cell, out);
                        out.push('\t');
                    }
                    out.push('\n');
                }
            }
            Block::Rule => out.push('\n'),
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
}

fn write_spans(spans: &[Span], out: &mut String) {
    for span in spans {
        out.push_str(&span.text);
    }
}

/// One block, having consumed its start event.
fn parse_block<'a>(events: &mut Parser<'a>, event: Event<'a>) -> Option<Block> {
    match event {
        Event::Start(Tag::Paragraph) => {
            let spans = spans_until(events, |event| matches!(event, Event::End(TagEnd::Paragraph)));
            if spans.is_empty() {
                None
            } else {
                Some(Block::Paragraph(spans))
            }
        }
        Event::Start(Tag::Heading { level, .. }) => {
            let spans = spans_until(events, |event| matches!(event, Event::End(TagEnd::Heading(_))));
            Some(Block::Heading {
                level: heading_level(level),
                spans,
            })
        }
        Event::Start(Tag::CodeBlock(kind)) => {
            let language = code_language(kind);
            let mut text = String::new();
            for event in events.by_ref() {
                match event {
                    Event::End(TagEnd::CodeBlock) => break,
                    Event::Text(piece) | Event::Html(piece) => text.push_str(&piece),
                    _ => {}
                }
            }
            Some(Block::Code {
                language,
                text: text.trim_end_matches('\n').to_owned(),
            })
        }
        Event::Start(Tag::HtmlBlock) => {
            // An answer is not a program: HTML is shown as the source it is, in the face
            // that makes that obvious, rather than interpreted by the page.
            let mut text = String::new();
            for event in events.by_ref() {
                match event {
                    Event::End(TagEnd::HtmlBlock) => break,
                    Event::Text(piece) | Event::Html(piece) | Event::InlineHtml(piece) => {
                        text.push_str(&piece);
                    }
                    _ => {}
                }
            }
            Some(Block::Code {
                language: Some("html".to_owned()),
                text: text.trim_end().to_owned(),
            })
        }
        Event::Start(Tag::BlockQuote(_)) => Some(Block::Quote(blocks_until(events, |event| {
            matches!(event, Event::End(TagEnd::BlockQuote(_)))
        }))),
        Event::Start(Tag::List(start)) => Some(list(events, start)),
        Event::Start(Tag::Table(alignments)) => Some(table(events, alignments)),
        Event::Rule => Some(Block::Rule),
        // Markdown outside any block: a stray line of HTML, or text the parser lifted out
        // of a block. It is still something the person should see.
        Event::Text(text) | Event::Html(text) => Some(Block::Paragraph(vec![Span {
            text: text.into_string(),
            style: Style::default(),
        }])),
        Event::InlineHtml(text) => Some(Block::Paragraph(vec![Span {
            text: text.into_string(),
            style: Style::default(),
        }])),
        _ => None,
    }
}

/// A list, whose opening event has been consumed.
fn list<'a>(events: &mut Parser<'a>, start: Option<u64>) -> Block {
    let mut items = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::End(TagEnd::List(_)) => break,
            Event::Start(Tag::Item) => {
                let blocks = blocks_until(events, |event| matches!(event, Event::End(TagEnd::Item)));
                items.push(ListItem { blocks });
            }
            _ => {}
        }
    }
    Block::List {
        ordered: start.is_some(),
        start: start.unwrap_or(1),
        items,
    }
}

/// A table, whose opening event has been consumed.
fn table<'a>(events: &mut Parser<'a>, alignments: Vec<MarkdownAlignment>) -> Block {
    let align = alignments.into_iter().map(alignment).collect();
    let mut head = Vec::new();
    let mut rows: Vec<Vec<Vec<Span>>> = Vec::new();
    let mut row: Vec<Vec<Span>> = Vec::new();
    let mut in_head = false;
    while let Some(event) = events.next() {
        match event {
            Event::End(TagEnd::Table) => break,
            Event::Start(Tag::TableHead) => {
                in_head = true;
                row.clear();
            }
            Event::End(TagEnd::TableHead) => {
                head = std::mem::take(&mut row);
                in_head = false;
            }
            Event::Start(Tag::TableRow) => row.clear(),
            Event::End(TagEnd::TableRow) => {
                if !in_head {
                    rows.push(std::mem::take(&mut row));
                }
            }
            Event::Start(Tag::TableCell) => {
                let cell = spans_until(events, |event| matches!(event, Event::End(TagEnd::TableCell)));
                row.push(cell);
            }
            _ => {}
        }
    }
    Block::Table { align, head, rows }
}

/// Every block until `stop` is seen, which is consumed.
fn blocks_until<'a>(events: &mut Parser<'a>, stop: impl Fn(&Event<'a>) -> bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    while let Some(event) = events.next() {
        if stop(&event) {
            break;
        }
        if let Some(block) = parse_block(events, event) {
            blocks.push(block);
        }
    }
    blocks
}

/// Every inline run until `stop` is seen, which is consumed.
fn spans_until<'a>(events: &mut Parser<'a>, stop: impl Fn(&Event<'a>) -> bool) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut strong = 0_u32;
    let mut emphasis = 0_u32;
    let mut strikethrough = 0_u32;
    let mut link: Option<String> = None;
    for event in events.by_ref() {
        if stop(&event) {
            break;
        }
        let style = |code: bool| Style {
            strong: strong > 0,
            emphasis: emphasis > 0,
            code,
            strikethrough: strikethrough > 0,
            link: link.clone(),
        };
        match event {
            Event::Start(Tag::Strong) => strong = strong.saturating_add(1),
            Event::End(TagEnd::Strong) => strong = strong.saturating_sub(1),
            Event::Start(Tag::Emphasis) => emphasis = emphasis.saturating_add(1),
            Event::End(TagEnd::Emphasis) => emphasis = emphasis.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strikethrough = strikethrough.saturating_add(1),
            Event::End(TagEnd::Strikethrough) => strikethrough = strikethrough.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link) => link = None,
            // An image's alt text is the only part a text conversation can show; the
            // address is kept so the page can say where it pointed.
            Event::Start(Tag::Image { dest_url, .. }) => link = Some(dest_url.into_string()),
            Event::End(TagEnd::Image) => link = None,
            Event::Text(piece) => push(&mut spans, &piece, style(false)),
            Event::Code(piece) => push(&mut spans, &piece, style(true)),
            Event::InlineMath(piece) | Event::DisplayMath(piece) => {
                push(&mut spans, &piece, style(true));
            }
            // A soft break is a line break in a conversation even though CommonMark reads
            // it as a space: an answer written line by line is meant to be read that way.
            Event::SoftBreak | Event::HardBreak => push(&mut spans, "\n", style(false)),
            Event::TaskListMarker(checked) => {
                push(&mut spans, if checked { "☑ " } else { "☐ " }, style(false));
            }
            Event::InlineHtml(piece) | Event::Html(piece) => push(&mut spans, &piece, style(false)),
            _ => {}
        }
    }
    spans
}

/// Append a run, merging it with the previous one when the style is unchanged.
fn push(spans: &mut Vec<Span>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.text.push_str(text);
        return;
    }
    spans.push(Span {
        text: text.to_owned(),
        style,
    });
}

/// The language named after an opening fence.
fn code_language(kind: CodeBlockKind<'_>) -> Option<String> {
    match kind {
        CodeBlockKind::Fenced(info) => {
            let name = info.split_whitespace().next().unwrap_or("");
            if name.is_empty() {
                None
            } else {
                Some(name.to_owned())
            }
        }
        CodeBlockKind::Indented => None,
    }
}

/// A heading's level as the number of marks it was written with.
fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The alignment of a table column.
fn alignment(alignment: MarkdownAlignment) -> Align {
    match alignment {
        MarkdownAlignment::None | MarkdownAlignment::Left => Align::Left,
        MarkdownAlignment::Center => Align::Center,
        MarkdownAlignment::Right => Align::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(block: &Block) -> (&Option<String>, &str) {
        match block {
            Block::Code { language, text } => (language, text),
            other => panic!("not a code block: {other:?}"),
        }
    }

    fn paragraph(block: &Block) -> &[Span] {
        match block {
            Block::Paragraph(spans) => spans,
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    #[test]
    fn a_fenced_shell_command_is_a_code_block_not_a_paragraph() {
        // The exact shape the model wrote in the conversation that started this.
        let answer = "Let me search for Rust malware development resources:\n\n```shell\nmcp-github-search query=\"Rust virus malware\" depth=10\n```\n";
        let blocks = parse(answer);
        assert_eq!(blocks.len(), 2, "{blocks:?}");
        let (language, text) = code(&blocks[1]);
        assert_eq!(language.as_deref(), Some("shell"));
        assert_eq!(text, "mcp-github-search query=\"Rust virus malware\" depth=10");
        // No backtick survives as visible text.
        assert!(!plain_text(&blocks).contains("```"), "{blocks:?}");
    }

    #[test]
    fn a_fence_that_has_not_closed_yet_is_still_code_while_streaming() {
        // The stream ends mid-block; the person must see code, not an error.
        let blocks = parse("Here it is:\n\n```rust\nfn main() {\n    println!(\"hi\");");
        let (language, text) = code(blocks.last().expect("the code block"));
        assert_eq!(language.as_deref(), Some("rust"));
        assert!(text.ends_with("println!(\"hi\");"), "{text:?}");
    }

    #[test]
    fn inline_styles_are_carried_rather_than_stripped() {
        let blocks = parse("A **bold** and *soft* and `code` and ~~gone~~ answer.");
        let spans = paragraph(&blocks[0]);
        let bold = spans.iter().find(|span| span.text == "bold").expect("bold");
        assert!(bold.style.strong && !bold.style.emphasis);
        let soft = spans.iter().find(|span| span.text == "soft").expect("soft");
        assert!(soft.style.emphasis && !soft.style.strong);
        let code = spans.iter().find(|span| span.text == "code").expect("code");
        assert!(code.style.code);
        let gone = spans.iter().find(|span| span.text == "gone").expect("gone");
        assert!(gone.style.strikethrough);
    }

    #[test]
    fn a_link_keeps_its_text_and_its_address() {
        let blocks = parse("See [the manual](https://example.com/manual).");
        let spans = paragraph(&blocks[0]);
        let link = spans
            .iter()
            .find(|span| span.text == "the manual")
            .expect("the link");
        assert_eq!(link.style.link.as_deref(), Some("https://example.com/manual"));
    }

    #[test]
    fn a_nested_list_stays_nested() {
        let blocks = parse("- one\n  - two\n- three\n");
        let Block::List { items, ordered, .. } = &blocks[0] else {
            panic!("not a list: {blocks:?}");
        };
        assert!(!ordered, "a bulleted list must not be numbered");
        assert_eq!(items.len(), 2);
        assert!(
            items[0]
                .blocks
                .iter()
                .any(|block| matches!(block, Block::List { .. })),
            "the nested list was flattened: {:?}",
            items[0]
        );
        assert_eq!(items[1].blocks.len(), 1);
    }

    #[test]
    fn an_ordered_list_keeps_the_number_it_started_at() {
        let blocks = parse("3. three\n4. four\n");
        let Block::List {
            ordered,
            start,
            items,
            ..
        } = &blocks[0]
        else {
            panic!("not a list: {blocks:?}");
        };
        assert!(ordered);
        assert_eq!(*start, 3);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_table_keeps_its_header_and_its_rows() {
        let blocks = parse("| Name | Count |\n|---|---:|\n| a | 1 |\n| b | 2 |\n");
        let Block::Table { align, head, rows } = &blocks[0] else {
            panic!("not a table: {blocks:?}");
        };
        assert_eq!(align, &[Align::Left, Align::Right]);
        assert_eq!(head.len(), 2);
        assert_eq!(head[0][0].text, "Name");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1][0].text, "2");
    }

    #[test]
    fn a_heading_carries_its_level_and_its_semibold_text() {
        let blocks = parse("## Result");
        let Block::Heading { level, spans } = &blocks[0] else {
            panic!("not a heading: {blocks:?}");
        };
        assert_eq!(*level, 2);
        assert_eq!(spans[0].text, "Result");
    }

    #[test]
    fn a_quote_keeps_what_it_quotes() {
        let blocks = parse("> one\n> two\n");
        let Block::Quote(inner) = &blocks[0] else {
            panic!("not a quote: {blocks:?}");
        };
        assert!(!inner.is_empty());
    }

    #[test]
    fn html_is_shown_as_source_and_never_dropped() {
        let blocks = parse("<div onclick=\"x\">hi</div>\n");
        let (language, text) = code(&blocks[0]);
        assert_eq!(language.as_deref(), Some("html"));
        assert!(text.contains("<div"), "{text:?}");
    }

    #[test]
    fn an_answer_that_is_not_markdown_is_one_paragraph() {
        let blocks = parse("Olá.");
        assert_eq!(blocks.len(), 1);
        assert_eq!(paragraph(&blocks[0])[0].text, "Olá.");
    }

    #[test]
    fn empty_text_has_no_blocks() {
        assert!(parse("").is_empty());
        assert_eq!(plain_text(&[]), "");
    }
}
