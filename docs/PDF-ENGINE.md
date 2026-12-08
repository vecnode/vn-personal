# PDF-ENGINE

The document engine: a typed model, a layout pass and a PDF writer, all in safe Rust with
no unbounded work. It replaces the part of `printpdf` that lays HTML out, and eventually
`printpdf` itself.

This file is the contract. A phase is done when its exit criterion in
[Phases](#phases) is met, on all three platforms, with `cargo xtask ci` green.

## What this replaces

Today `crates/host/src/docproc.rs` builds an HTML string, hands it to
`printpdf::PdfDocument::from_html_with_cache`, and then asks the finished PDF two
questions it should never have had to ask:

| today | why it exists |
|---|---|
| `PdfDocument::from_html_with_cache` | azul-layout runs HTML + CSS, including a system font scan |
| `document.extract_text_boxes()` in `locate()` | to find which page each heading landed on, for the contents page |
| `document.extract_text_boxes()` in `add_links()` | to find the rectangle behind each link label |
| two layout passes (`draft`, then the finished document) | because the first pass cannot know how many pages the contents takes |
| `rows_per_page()` | a hard-coded guess at the contents' height |
| `printpdf::html::build_font_pool` | scans every font installed on the machine |

Every one of those is a consequence of the layout engine not saying where it put things.
Our engine says. `locate`, `add_links`, the draft pass, `rows_per_page` and the font pool
are all deleted, not replaced.

**Not in scope:** the renderer. `wgpu` stays exactly as it is; nothing in this document
touches `eframe`, `egui-wgpu` or the window. The reader (`hayro`), the downloader and every
other page are untouched.

## Why

Measured on the CI profile, from `cargo build --profile ci --timings` (the whole window
build is 113 s):

| crate | compile |
|---|---|
| azul-layout | 31.8 s |
| azul-core | 20.0 s |
| allsorts-azul | 16.9 s |
| printpdf | 12.0 s |
| lopdf | 9.9 s |
| rust-fontconfig | 7.1 s |
| **PDF stack** | **97.7 s of 113 s** |

Removing `printpdf` from the workspace takes the graph from 381 crates to 323 (measured).
Dropping only its `html` feature takes it to 362, because `allsorts-azul` and `lopdf` are
non-optional in `printpdf` and stay. That is why this is a replacement and not a feature
flag.

## The shape

```
Markdown ──pulldown-cmark──▶ model ──layout──▶ pages ──writer──▶ bytes
                              ▲                  ▲
                          vnp-core           vnp-core        vnp-host
                          (pure)             (pure)          (the machine)
                              │
                        Metrics (injected: harfrust in the host, a mock in tests)
```

Three layers, one rule each:

1. **`vnp-core::docproc::model`** — a typed document. No I/O, no clock, no thread.
2. **`vnp-core::docproc::layout`** — a pure function of the document, the frame, the style
   and a metrics source. Every decision is testable without a font file.
3. **`vnp-host::docproc::pdf`** — the writer. The only layer that owns bytes, files and
   the font files.

The CSS strings in `crates/core/src/docproc/template.rs` go away with the HTML: the
`Spec` (margins, type scale, palette, flow rules) stays as data, and it drives a typed
`Style` instead of a stylesheet. There is no CSS parser, no cascade and no selector
matching, because the document is not written by strangers: we build it.

## The model

```rust
pub struct Document { pub blocks: Vec<Block> }

pub enum Block {
    Paragraph(Vec<Inline>),
    Heading { level: u8, number: Option<String>, spans: Vec<Inline> },
    List { ordered: bool, start: u64, items: Vec<Item> },
    Quote(Vec<Block>),
    Code { text: String, language: Option<String> },
    Table { head: Vec<Vec<Inline>>, rows: Vec<Vec<Vec<Inline>>>, align: Vec<Align> },
    Rule,
    Image { src: String, alt: String, width_px: u32, height_px: u32 },
    PageBreak,
    Footnote { label: String, blocks: Vec<Block> },
    Html(String),
    Cover { title: String, subtitle: Option<String>, author: Option<String>, date: Option<String> },
    Contents { rows: Vec<(String, Option<usize>)> },
}

pub struct Item { pub task: Option<bool>, pub blocks: Vec<Block> }

pub enum Inline {
    Text { text: String, style: Style },
    Link { url: String, spans: Vec<Inline> },
    Image { src: String, alt: String, width_px: u32, height_px: u32 },
    Break,
    Note(String),
}

pub struct Style { pub strong: bool, pub emphasis: bool, pub code: bool, pub strike: bool }
```

Built straight from `pulldown_cmark` events. The extensions the converter already enables — tables,
footnotes, task lists, strikethrough, smart punctuation — map one-to-one. No HTML string is produced, so
there is no escaping step and no place for a `"` to end an attribute. Adjacent runs of one style merge into
one run, and 64 levels of nesting is a refusal (`ModelError::TooDeep`), not a stack overflow. Raw HTML is
kept as `Block::Html` and printed as text rather than silently dropped.

`Style` is resolved data, not a selector: family, size, leading, colour, weight, slant,
letter-spacing, case, align, background, padding, border, margins. It comes from the
template's `Spec` plus the person's overrides, computed once per document.

## The layout engine

Signature, in `vnp-core`:

```rust
pub fn layout(document: &Document, frame: &Frame, style: &Style, metrics: &dyn Metrics)
    -> anyhow::Result<Layout>;
```

`Metrics` is the only thing the layout cannot compute itself:

```rust
pub trait Metrics {
    fn advance(&self, face: Face, size: Pt, text: &str) -> Pt;
    fn ascent(&self, face: Face, size: Pt) -> Pt;
    fn descent(&self, face: Face, size: Pt) -> Pt;
    fn line_gap(&self, face: Face, size: Pt) -> Pt;
}
```

`Face` is one of the three bundled faces. The host implements it with `skrifa` over bytes
it already has; the tests implement it with a 500-unit-per-em mock, so a geometry test is a
plain assertion and not a rendering.

Stages, in order:

1. **Box tree** — blocks become boxes with margins, padding, borders and a background;
   inline runs become styled spans. Margins collapse between siblings (vertically adjacent
   blocks), which is what makes `h2` not float above its paragraph.
2. **Line breaking** — greedy, with hyphenation at the last break opportunity when the
   word does not fit. Justification distributes the leftover space across the gaps, and
   leaves the last line of a paragraph alone.
3. **Pagination** — blocks flow into pages of the frame's height. `break-before` is
   honoured on a section heading and a page break; `break-after: avoid` keeps a heading
   with the first two lines of what follows; a widow or orphan line pushes the paragraph
   to the next page. A table header repeats at the top of every page the table crosses.
4. **Emission** — `Layout { pages: Vec<Page> }`, and each page carries `runs` (placed
   glyph runs), `fills`, `rules`, `links` (rect + URL) and `headings` (page + rect).

Because step 4 reports where the headings are, the contents page is built from the layout
it is part of: pass one lays the body out, asks it for the heading pages, and the finished
document is assembled once. There is no draft document and no text extraction.

Cancellation is a parameter of the loop, not of the algorithm: the caller's token is
checked between blocks and between pages, and a cancelled layout returns `Err` without a
partial file.

## The PDF writer

A linear PDF: object table, one content stream per page, xref, trailer. No incremental
update, no object streams, no encryption.

- **Fonts** — the three bundled faces, from `include_bytes!`. Each becomes a Type0 font
  with `Identity-H` encoding and a CIDFontType2 descendant: `FontFile2` (the TrueType
  bytes), `W` widths from `hmtx`, `/CIDToGIDMap /Identity`, and a `ToUnicode` CMap so text
  is selectable and searchable. Metrics come from `head`, `hhea`, `maxp`, `hmtx` and
  `OS/2`; the character map from `cmap` formats 4 and 12.
- **Images** — a JPEG is embedded as `DCTDecode` with no re-encode. A PNG is decoded
  (already a dependency) and its pixels written as `FlateDecode` RGB. Both are XObjects.
- **Links** — an annotation per rectangle: `/Subtype /Link`, `/Rect`, `/A << /S /URI >>`.
  The rectangle comes from the layout, not from a text search.
- **Outline** — one bookmark per heading, from the layout's heading list. This is new: the
  current documents have no bookmarks at all.
- **Metadata** — `/Title`, `/Author`, `/Creator`, `/Producer`.
- **Byte-stable** — no creation date, no random `/ID`, `BTreeMap` everywhere, floats
  formatted to three decimals. The same input produces the same bytes on every platform,
  which is what makes a fixture hash a meaningful test.

## Three platforms

The engine has no platform-specific code. That is a design constraint, not an accident, and
it is enforced by the existing cross-target clippy job on Linux for
`x86_64-unknown-linux-gnu` and `x86_64-apple-darwin`.

| concern | Windows | Linux | macOS |
|---|---|---|---|
| fonts | bundled, `include_bytes!` — no system scan, no `fontconfig`, no CoreText | same | same |
| text encoding | UTF-8 in memory; PDF strings are PDFDocEncoding or UTF-16BE, written as bytes | same | same |
| binary output | `fs::write` — Rust never translates `\n` to `\r\n` | same | same |
| atomic replace | sibling temp + `std::fs::rename`; on Windows a rename over an existing file fails, so the existing `write_atomic` helper removes first and reports a failure instead of a half file | `rename` replaces | `rename` replaces |
| path joining | `Path::join` only; a page never builds a path | same | same |
| offsets | `u64` throughout; PDF lengths are ASCII decimal | same | same |
| float text | `{:.3}` — Rust's float formatting is deterministic across platforms | same | same |
| line endings in sources | repository normalises | n/a | n/a |

The output of a conversion is byte-identical on all three. A platform that cannot
reproduce a fixture hash is a bug, and the CI matrix is what catches it.

## Real-time safety

"Real-time" here means the window never waits on the converter and never meets an unbounded
loop: the conversion is a worker job, and the person can cancel it, close the page, or
start a second one.

- **Runs as a job.** `docproc::convert` is called from `apps/vn-personal/src/worker.rs` on
  the job thread. The UI thread never calls it and never joins it.
- **Cancellation.** The `AtomicBool` the worker already owns is checked between blocks and
  between pages. A cancelled conversion removes its temporary file and returns the
  `Cancelled` outcome the runner already understands.
- **Bounded work.** `MAX_MARKDOWN_BYTES` (8 MiB) stays. New: at most 5 000 pages, at most
  64 levels of nesting (lists and quotes), at most 20 MiB per image and the same decoded
  pixel cap the reader uses. A document over a budget fails with a sentence, never by
  hanging.
- **Bounded memory.** A page's content stream is written to the object table as soon as
  the page is finished, so peak memory is one page of runs plus the three font files, not
  the whole document's glyphs.
- **No recursion without a floor.** Nested lists and quotes are walked iteratively with a
  depth counter; 64 is a refusal, not a stack overflow.
- **No panic.** `unsafe_code = "forbid"`, `unwrap_used`/`expect_used`/`panic` denied by the
  workspace lints. Every float that reaches a coordinate is checked with `is_finite`. An
  index is a `get`.
- **Deterministic.** No clock, no `HashMap` order, no randomness. The caller passes the
  timestamp it already has.

## Testing

1. **Geometry, without a font.** Layout tests run against the mock `Metrics` and assert
   positions and page numbers. This is where line breaking, justification, pagination and
   widow control are proved.
2. **The corpus.** `docs/*.md` plus one stress document (long headings, a table that spans
   pages, nested lists, a code block wider than the measure, an image, footnotes, a URL
   with no break opportunity). Every page of it is diffed against the current printpdf
   output.
3. **The visual diff.** `cargo xtask-pdf pdf-diff a.pdf b.pdf` rasterises both with
   `hayro` (already a dependency, already the app's own renderer) and reports, per page,
   the percentage of pixels outside a tolerance. The acceptance threshold is 0.5 % for
   body pages. It is a number, not an opinion.
4. **The structure.** `pdfinfo` in development, and `pdf-diff` in CI, prove the file parses.
   The text layer is checked by extracting through the `ToUnicode` map and comparing the
   words with the Markdown.
5. **Byte stability.** The same input hashed twice is one hash; the same input on Windows
   and Linux is one hash.

## Phases

| phase | work | exit criterion | days |
|---|---|---|---|
| 0 | **Harness + spike.** `cargo xtask-pdf pdf-diff a.pdf b.pdf` renders both with hayro and reports differing pixels. `pdf-render` writes PNGs. A hand-written two-page PDF with three faces, an image, a link and a bookmark, in `xtask/src/pdf/`. | the spike opens in Chrome, Acrobat and hayro; `pdfinfo` reads it; the diff harness reports a number — **done, commit `8a37e2a`** | 2–3 |
| 1 | **Model + Markdown mapping.** Typed `Document` from `pulldown-cmark`; `Style` from `Spec`. Built beside `html.rs`, which stays the working path. | every construct `html.rs` emits has a model test: headings, lists, tables, code, quotes, images, footnotes, task lists, links — **done, 18 tests** | 3–4 |
| 2 | **Metrics + line breaking.** The TrueType tables move from `xtask/src/pdf/font.rs` to `vnp-host::docproc::font`; `Metrics` behind the trait, mock in tests. Greedy breaking and justification. | paragraph geometry within 0.5 pt of the current output — **done, measured 0.00 pt**: ours and `printpdf`'s `shape_line` agree exactly on every line and word at 9, 10.5 and 12 pt | 4–6 |
| 3 | **Blocks + pagination.** Margins, borders, backgrounds, lists, tables with a repeating header, `pre`, quotes, widows and orphans. | the contents page's page count is exact; no heading or first line is orphaned — **done**: twelve block tests, a 12-row contents taking exactly 4 pages (2 + 4 + 4 + 2), and a heading that moves off a page with one line left for it | 6–10 |
| 4 | **PDF writer, and hyphenation against the corpus baseline.** Fonts, images, links, metadata, outline — moved from `xtask/src/pdf/` into `crates/host/src/docproc/pdf/`, and the spike's copies deleted. | text is selectable and searchable ✅ (pdftotext reads the accented prose back); bookmarks and a ToUnicode map ✅; the diff against the old output **is still to run** — it needs a baseline the old path produces, which is Phase 5's switch; hyphenation is still absent | 6–8 |
| 5 | **Furniture, cover, contents in the engine.** A cover block, the page numbers at the foot, and the rows the contents page prints. | the cover sets title, subtitle, author and date; the furniture numbers the pages it is given; the contents rows are the headings with their pages — **done, 3 tests**; the switch that deletes `locate`, `add_links` and `rows_per_page` moved to the cutover, where the old path goes | 2–3 |
| 6 | **Cutover.** Switch `docproc::convert` to the engine and delete `locate`, `add_links`, `rows_per_page`, `html.rs`, `furniture.rs` and the CSS strings; then remove `printpdf`; update `THIRD-PARTY-NOTICES.md`, `ARCHITECTURE.md`, `AGENTS.md` and the CI note. | `cargo xtask ci` green; 381 → ~323 crates; cold build ~35–40 s | 1–2 |

Total: 24–36 development days.

**Phases 1–5 are additive.** The window keeps converting documents at every commit on
`dev`, so the old path stays live until the cutover: `html.rs`, the CSS and `printpdf` are
deleted at Phase 6, not before. A phase that only adds code is a phase that cannot leave
`main` unable to convert. The one exception is the font tables, which move in Phase 2 and
leave a copy in `xtask` for the spike until Phase 4 deletes it.

Phase 0 lived in `xtask` because it was a spike; Phase 4 moves the writer into `vnp-host`,
where it belongs. The diff harness stays in `xtask` for good.

### Where the harness lives, and why it is a feature

`pdf-diff` and `pdf-render` need `hayro`, a rasteriser with a large tree. `xtask` builds
with the dev profile for every gate run, so a dependency there costs the gate a second
compile of that tree at a different optimisation level. They are therefore behind a
`pdf` feature:

```bash
cargo xtask ci                      # the gate, no rasteriser
cargo xtask-pdf pdf-diff a.pdf b.pdf   # the harness, alias in .cargo/config.toml
```

## Risks and decisions

| risk | decision |
|---|---|
| hyphenation changes line breaks and page counts | `hyphenation` is already in the tree (via azul today); keep en/pt patterns and re-baseline the screenshots once |
| kerning and ligatures are lost | settled: the metrics shape with `harfrust` (already compiled through `epaint`), so the widths match the engine being replaced to 0.00 pt. A string that cannot be shaped falls back to its advance widths |
| tables are the hardest CSS feature here | v1 repeats the header and never splits a row; a row taller than the page is a refusal with a sentence |
| a document with no subsetting is ~2–3 MB | acceptable for v1; `subsetter` later if it matters |
| the look changes | the hayro diff is the gate, and `printpdf` stays behind a `legacy` feature for one release so a regression can be bisected |
| the CSS was editable | the `Spec` stays editable as data; the CSS strings were never the contract, the rendering was |

## Cutover and rollback

Printpdf stays compiled behind an off-by-default `legacy` feature from Phase 4 until the
release after the cutover. If the diff regresses in the field, the person's document is
still convertible by rebuilding with that feature, and the bug has a fixture to reproduce
against.

## Appendix: the harness

```bash
# the spike, and a rendering of it
cargo xtask-pdf pdf-spike                     # -> target/spike/spike.pdf
cargo xtask-pdf pdf-render target/spike/spike.pdf target/spike/png

# a visual diff between two documents
cargo xtask-pdf pdf-diff before.pdf after.pdf --max-percent 0.5
```

`pdf-diff` exits non-zero when any page is over the threshold, so it is a check and not a
report. `pdf-render` writes one PNG per page and prints the ink coverage, which is how a
blank page is told from a white one.
## Remaining: the second half of Phase 6

`docproc::convert_markdown` is the engine end to end and is proved by a test. What is left is
one commit, in this order, because the converter cannot be between the two states:

1. **Baseline first.** With the old path still live, write the corpus (`docs/*.md` plus one
   stress document) through `convert` into `target/tmp/baseline/`. Once the old path is
   deleted those files cannot be made again.
2. **Switch.** `render_document` calls `render_parts(parts, output, options)` and nothing
   else; the `fonts` and `pool` parameters go, and with them `font_files`, `font_map` and
   `build_font_pool`.
3. **Delete** `html.rs`, `furniture.rs`, `layout()` (the HTML one), `locate`, `add_links`,
   `trim_word`, `page_options`, and the CSS strings in `template.rs`.
4. **Drop `printpdf`** from `crates/host/Cargo.toml` and the workspace table; `image` stays.
   The graph goes from 381 crates to about 323.
5. **Compare.** `cargo xtask-pdf pdf-diff target/tmp/baseline/x.pdf target/tmp/new/x.pdf`
   for every corpus file, and record the worst page. This is the number the whole project
   exists to make small; nothing before it can claim the engine is faithful.
6. **Say it.** `THIRD-PARTY-NOTICES.md` loses printpdf, lopdf, azul and allsorts;
   `ARCHITECTURE.md` describes the three layers; `AGENTS.md`'s converter paragraph stops
   naming HTML and printpdf; the table above gets its Phase 6 row.