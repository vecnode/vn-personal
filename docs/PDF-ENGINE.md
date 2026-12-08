# PDF-ENGINE

The document engine: a typed model, a layout pass and a PDF writer, all in safe Rust with
no unbounded work. It replaced the part of `printpdf` that laid HTML out, and then
`printpdf` itself: 0.1.7 deleted the HTML path, the CSS and the dependency.

This file is the contract. A phase is done when its exit criterion in
[Phases](#phases) is met, on all three platforms, with `cargo xtask ci` green.

## What this replaced

Until 0.1.7 `crates/host/src/docproc.rs` built an HTML string, handed it to
`printpdf::PdfDocument::from_html_with_cache`, and then asked the finished PDF two
questions it should never have had to ask:

| then | why it existed |
|---|---|
| `PdfDocument::from_html_with_cache` | azul-layout runs HTML + CSS, including a system font scan |
| `document.extract_text_boxes()` in `locate()` | to find which page each heading landed on, for the contents page |
| `document.extract_text_boxes()` in `add_links()` | to find the rectangle behind each link label |
| two layout passes (`draft`, then the finished document) | because the first pass cannot know how many pages the contents takes |
| `rows_per_page()` | a hard-coded guess at the contents' height |
| `printpdf::html::build_font_pool` | scans every font installed on the machine |

Every one of those was a consequence of the layout engine not saying where it put things.
Our engine says. `locate`, `add_links`, the draft pass, `rows_per_page`, the font pool,
`html.rs`, `furniture.rs` and the CSS are deleted, not replaced.

**Not in scope:** the renderer. `wgpu` stays exactly as it is; nothing in this document
touches `eframe`, `egui-wgpu` or the window. The reader (`hayro`), the downloader and every
other page are untouched.

## Why

Measured on the CI profile, from `cargo build --profile ci --timings` before the cutover
(the whole window build was 113 s):

| crate | compile |
|---|---|
| azul-layout | 31.8 s |
| azul-core | 20.0 s |
| allsorts-azul | 16.9 s |
| printpdf | 12.0 s |
| lopdf | 9.9 s |
| rust-fontconfig | 7.1 s |
| **PDF stack** | **97.7 s of 113 s** |

Removing `printpdf` from the workspace took the graph from 381 crates to **321** (measured
with `cargo tree --workspace --edges normal,build`, whose name count is what the 381 was).
Dropping only its `html` feature would have taken it to 362, because `allsorts-azul` and
`lopdf` were non-optional in `printpdf` and would have stayed. That is why this was a
replacement and not a feature flag.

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

1. **`vn_doc::model`** — a typed document. No I/O, no clock, no thread.
2. **`vn_doc::layout`** — a pure function of the document, the frame, the style
   and a metrics source. Every decision is testable without a font file.
3. **`vn_doc::pdf`** — the writer. It owns bytes in memory and the embedded faces; the
   file itself is `vnp-host`'s. (Before suite 0.4.0 these three lived in
   `vnp-core::docproc` and `vnp-host::docproc::pdf`.)

The CSS strings that lived in `crates/core/src/docproc/template.rs` went with the HTML: the
`Spec` (margin, type scale, palette, flow rules) stays as data, and it drives the layout's
frame, scale and palette instead of a stylesheet. There is no CSS parser, no cascade and no
selector matching, because the document is not written by strangers: we build it.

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
2. **The corpus.** `docs/*.md` plus `crates/host/tests/fixtures/stress.md` (long headings, a
   table that spans pages, nested lists, a code block wider than the measure, an image,
   footnotes, a URL with no break opportunity). `cargo test -p vnp-host --test corpus --
   --ignored` converts it, with `VNP_CORPUS_OUT` naming the folder. The baseline of the old
   path was written the same way before the cutover, so the two can be diffed.
3. **The visual diff.** `cargo xtask-pdf pdf-diff a.pdf b.pdf` rasterises both with
   `hayro` (already a dependency, already the app's own renderer) and reports, per page,
   the percentage of pixels outside a tolerance. The threshold was set at 0.5 % for body
   pages; the cutover did not meet it, and [the record](#the-cutover-record) says by how
   much and why. It is a number, not an opinion.
4. **The structure.** `pdfinfo` in development, and `pdf-diff` in CI, prove the file parses.
   The text layer is checked by extracting through the `ToUnicode` map and comparing the
   words with the Markdown.
5. **Byte stability.** The same input hashed twice is one hash; the same input on Windows
   and Linux is one hash.

## Phases

| phase | work | exit criterion | days |
|---|---|---|---|
| 0 | **Harness + spike.** `cargo xtask-pdf pdf-diff a.pdf b.pdf` renders both with hayro and reports differing pixels. `pdf-render` writes PNGs. A hand-written two-page PDF with three faces, an image, a link and a bookmark, in `xtask/src/pdf/`. | the spike opens in Chrome, Acrobat and hayro; `pdfinfo` reads it; the diff harness reports a number — **done, commit `8a37e2a`** | 2–3 |
| 1 | **Model + Markdown mapping.** Typed `Document` from `pulldown-cmark`; `Style` from `Spec`. Built beside `html.rs`, which stays the working path. | every construct `html.rs` emitted has a model test: headings, lists, tables, code, quotes, images, footnotes, task lists, links — **done, 18 tests** (plus a 20th for the tight-list runs the cutover exposed) | 3–4 |
| 2 | **Metrics + line breaking.** The TrueType tables move from `xtask/src/pdf/font.rs` to `vnp-host::docproc::font`; `Metrics` behind the trait, mock in tests. Greedy breaking and justification. | paragraph geometry within 0.5 pt of the current output — **done, measured 0.00 pt**: ours and `printpdf`'s `shape_line` agreed exactly on every line and word at 9, 10.5 and 12 pt, until the parity test was deleted with `printpdf` | 4–6 |
| 3 | **Blocks + pagination.** Margins, borders, backgrounds, lists, tables with a repeating header, `pre`, quotes, widows and orphans. | the contents page's page count is exact; no heading or first line is orphaned — **done**: twelve block tests, a 12-row contents taking exactly 4 pages (2 + 4 + 4 + 2), and a heading that moves off a page with one line left for it | 6–10 |
| 4 | **PDF writer, and hyphenation against the corpus baseline.** Fonts, images, links, metadata, outline — moved from `xtask/src/pdf/` into `crates/host/src/docproc/pdf/`, and the spike's copies deleted. | text is selectable and searchable ✅ (pdftotext reads the accented prose back); bookmarks and a ToUnicode map ✅; the diff against the old output ✅ — [the record](#the-cutover-record) is 6.38 % on the worst page, and page counts differ; hyphenation is still absent | 6–8 |
| 5 | **Furniture, cover, contents in the engine.** A cover block, the reading template's title block, the page numbers at the foot, and the rows the contents page prints. | the cover sets title, subtitle, author and date; the title block sets the front matter above the first page's prose; the furniture numbers the pages it is given; the contents rows are the headings with their pages — **done, 6 tests** | 2–3 |
| 6 | **Cutover.** Switch `docproc::convert` to the engine and delete `locate`, `add_links`, `rows_per_page`, `html.rs`, `furniture.rs` and the CSS strings; then remove `printpdf`; update `THIRD-PARTY-NOTICES.md`, `ARCHITECTURE.md`, `AGENTS.md` and the CI note. | `cargo xtask ci` green; 381 → **321** crates; cold build **90 s measured** here against the 35–40 s estimate — **done in 0.1.7** | 1–2 |

Total: 24–36 development days.

**Phases 1–5 were additive.** The window kept converting documents at every commit on
`dev`, so the old path stayed live until the cutover: `html.rs`, the CSS and `printpdf` were
deleted at Phase 6, not before. A phase that only adds code is a phase that cannot leave
`main` unable to convert. The one exception is the font tables, which moved in Phase 2 and
left a copy in `xtask` for the spike until Phase 4 deleted it.

Phase 0 lived in `xtask` because it was a spike; Phase 4 moved the writer into `vnp-host`,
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
| hyphenation changes line breaks and page counts | hyphenation is still absent: a word wider than the measure overflows rather than being cut where the language would not cut it. Adding it later re-baselines the corpus |
| kerning and ligatures are lost | settled: the metrics shape with `harfrust` (already compiled through `epaint`), and they agreed with the engine being replaced to 0.00 pt. A string that cannot be shaped falls back to its advance widths |
| tables are the hardest CSS feature here | v1 repeats the header and never splits a row; a row taller than the page is a refusal with a sentence. Equal columns mean a long unbreakable cell can overflow into its neighbour |
| a document with no subsetting is large | measured: the corpus PDFs are 0.46–0.75 MB each for one to 38 pages, because the three faces are embedded whole. Acceptable for v1; `subsetter` later if it matters |
| the look changes | measured in [the record](#the-cutover-record) rather than assumed. A rollback is the previous tag: `printpdf` was deleted, not left behind a feature |
| the CSS was editable | the `Spec` stays editable as data; the CSS strings were never the contract, the rendering was |

## Cutover and rollback

0.1.7 is the cutover. `html.rs`, `furniture.rs`, the HTML layout, `locate`, `add_links`,
`rows_per_page`, the font pool and the CSS strings are deleted, and `printpdf` — with
`lopdf`, azul and allsorts — is out of the graph. The plan's "printpdf stays behind a
`legacy` feature for one release" clause was dropped because the same plan's exit criterion
is to remove `printpdf`: leaving it compiled would have kept the 60 crates it brought.

A regression is therefore bisected against git, not against a feature: `main` at `v0.1.6`
is the old converter, and the corpus harness reproduces both sides of the diff.

## The cutover record

Measured on 2026-12-08, on Windows, dev profile for the harness and `--profile ci` for the
build. Both sides convert the same `docs/`: the engine's output is in `target/tmp/new`, and
the old path's is in `target/old-tree/target/tmp/baseline2`, a worktree at the last
pre-cutover commit, so the documentation edits in this commit are not counted as rendering
differences. Neither folder is committed;
`cargo test -p vnp-host --test corpus -- --ignored` remakes the engine's side.

| file | old pages | engine pages |
|---|---|---|
| ARCHITECTURE | 4 | 5 |
| PDF-ENGINE | 12 | 13 |
| PORT-NOTES | 4 | 5 |
| PORT-PLAN | 33 | 38 |
| README | 1 | 1 |
| SUMMARY | 1 | 1 |
| UI | 3 | 4 |
| stress | 4 | 5 |
| stress-report | 6 | 7 |

`pdf-diff` refuses a pair whose page counts differ, so only README and SUMMARY can be
compared at all:

| file | worst page |
|---|---|
| README | **6.38 %** |
| SUMMARY | **0.69 %** |

**The engine is not a pixel-for-pixel replacement, and the 0.5 % threshold is not met.**
The differences are understood and are not silent:

- **Pagination is stricter.** A paragraph that cannot put two lines at the foot of a page
  moves as a whole, as Phase 3 designed; the old CSS engine left a line behind. That is
  most of the page-count difference, and it grows with the length of the document.
- **The page furniture is the number alone.** The footer prints `3`, not `3 / 4`, and the
  header line that repeated the document's title is not drawn. The layout has no running
  elements yet. That is most of README's 6.38 %.
- **Equal table columns.** A long unbreakable cell (a path, a URL) can run into the next
  column, where the old auto layout widened the column.
- **Hyphenation is absent**, so a very long word overflows instead of being broken.

What *is* faithful: the text layer (accented prose extracts with `pdftotext`), the
bookmarks, the link annotations, the titles and authors, the contents rows (now checked
against the footer they name), and the corpus's structure. `cargo xtask ci` is green,
the graph is 476 crates, and the corpus harness is the fixture a future fix reproduces
against.

## Appendix: the harness

```bash
# a rendering of a document
cargo xtask-pdf pdf-render a.pdf out/

# a visual diff between two documents
cargo xtask-pdf pdf-diff before.pdf after.pdf --max-percent 0.5
```

`pdf-diff` exits non-zero when any page is over the threshold, so it is a check and not a
report. `pdf-render` writes one PNG per page and prints the ink coverage, which is how a
blank page is told from a white one.