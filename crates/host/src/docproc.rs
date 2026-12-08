//! Markdown to PDF, in process.
//!
//! The converter is `pulldown-cmark` for the Markdown and `printpdf` for the page: the
//! prose becomes HTML, the HTML is paginated by the layout engine, and the cover, the
//! contents page, the page numbers and the header and footer are added around it — the
//! cover and the contents as HTML, the furniture as drawing operations, from the words the
//! engine placed. No pandoc, no TeX, no container.

mod font;
mod furniture;
mod html;
mod outline;
pub mod pdf;

pub use font::Faces;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, bail};
use printpdf::html::SharedFontPool;
use printpdf::{
    Actions, Base64OrRaw, GeneratePdfOptions, LinkAnnotation, Op, PdfDocument, PdfSaveOptions, PdfWarnMsg,
    Pt, Rect,
};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use vn_core::output::LogEntry;
use vnp_core::docproc::Spec;
use vnp_core::docproc::hex_rgb;
use vnp_core::docproc::layout::{Colour, Frame, Metrics, Palette, Scale, furnish, layout as lay_out};
use vnp_core::docproc::model::{self, Block};
use vnp_core::docproc::{ConvertOptions, ConvertReport, ConvertedFile, Paper};

use crate::paths::Paths;
use crate::store;

use furniture::PagePlan;
use outline::{Heading, Meta, Outline, outline, split_frontmatter};

/// The Inter regular face, bundled with the application (SIL OFL 1.1).
const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

/// The Inter semibold face, for headings.
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");

/// The JetBrains Mono face, for code (SIL OFL 1.1).
const JETBRAINS: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// The largest Markdown file that will be read.
const MAX_MARKDOWN_BYTES: u64 = 8 * 1024 * 1024;

/// The largest image that will be handed to the layout engine.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// Convert the Markdown the person named.
///
/// One input is one document: a file becomes one PDF, and a folder keeps its old meaning —
/// every `.md` under it becomes its own PDF, mirroring the folder's structure under a
/// timestamped folder in the output root. Several inputs are one book: they are read in the
/// order given, numbered as one outline, and written as a single PDF.
///
/// # Errors
///
/// An input does not exist or is not Markdown, nothing under a folder is Markdown, a file
/// cannot be read, or the PDF engine refuses a document.
pub fn convert(
    _paths: &Paths,
    inputs: &[String],
    output_root: &Path,
    options: &ConvertOptions,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<ConvertReport> {
    if inputs.is_empty() {
        bail!("nothing was handed to the converter");
    }
    let mut roots = Vec::with_capacity(inputs.len());
    for input in inputs {
        roots.push(std::fs::canonicalize(input).with_context(|| format!("could not find {input}"))?);
    }
    let stamp = folder_stamp();
    let folder = output_root.join(format!("pdf-{stamp}"));
    std::fs::create_dir_all(&folder)
        .map_err(|error| anyhow::anyhow!("could not create {}: {error}", folder.display()))?;

    let files = font_files();
    let fonts = font_map(&files);
    let families = ["Inter", "Inter SemiBold", "JetBrains Mono"];
    // The system's fonts are scanned once per run, not once per document and not once per
    // layout pass.
    let pool = printpdf::html::build_font_pool(&files, Some(&families));
    let mut converted = Vec::new();
    let mut warnings = 0_usize;

    if roots.len() == 1 {
        let root = &roots[0];
        let sources = collect_markdown(root)?;
        if sources.is_empty() {
            bail!("no .md or .markdown file was found under {}", root.display());
        }
        let base = if root.is_dir() {
            root.clone()
        } else {
            root.parent().unwrap_or(root).to_path_buf()
        };
        for source in sources {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            let relative = source.strip_prefix(&base).unwrap_or(&source);
            let output = folder.join(relative).with_extension("pdf");
            if let Some(parent) = output.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| anyhow::anyhow!("could not create {}: {error}", parent.display()))?;
            }
            let outcome = convert_one(&source, &output, options, &fonts, &pool, cancel, report)?;
            warnings += outcome.warnings;
            converted.push(ConvertedFile {
                source: source.display().to_string(),
                output: output.display().to_string(),
                pages: outcome.pages,
            });
            report(LogEntry::Info(format!(
                "[DOC] {} → {} ({} página(s))",
                relative.display(),
                output.display(),
                outcome.pages
            )));
        }
    } else {
        let mut sources: Vec<PathBuf> = Vec::new();
        let mut seen = BTreeSet::new();
        for root in &roots {
            if root.is_dir() {
                for source in collect_markdown(root)? {
                    if seen.insert(source.clone()) {
                        sources.push(source);
                    }
                }
            } else if root.is_file() && is_markdown(root) {
                if seen.insert(root.clone()) {
                    sources.push(root.clone());
                }
            } else {
                bail!("{} is not a Markdown file or a folder", root.display());
            }
        }
        if sources.is_empty() {
            bail!("no .md or .markdown file was found in the sequence");
        }
        let output = folder.join(format!("{}-sequencia.pdf", stem_of(&sources[0])));
        let outcome = convert_sequence(&sources, &output, options, &fonts, &pool, cancel, report)?;
        warnings += outcome.warnings;
        let listed = sources
            .iter()
            .map(|source| source.display().to_string())
            .collect::<Vec<_>>()
            .join(" + ");
        converted.push(ConvertedFile {
            source: listed,
            output: output.display().to_string(),
            pages: outcome.pages,
        });
        report(LogEntry::Info(format!(
            "[DOC] {} documento(s) → {} ({} página(s))",
            sources.len(),
            output.display(),
            outcome.pages
        )));
    }

    Ok(ConvertReport {
        folder: folder.display().to_string(),
        files: converted,
        warnings,
    })
}

/// Create the output folder when it is missing, then ask it to take a file.
///
/// The default output is `output/` beside the executable, which a fresh distribution does
/// not ship; the folder is made once, and the write test then proves it is usable rather
/// than merely present.
///
/// # Errors
///
/// The folder cannot be created, or a file cannot be written in it.
pub fn prepare_output_root(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    check_output_root(root)
}

/// Whether a folder can take the PDFs, without leaving anything behind.
///
/// The conversion creates a folder under the root. A root that refuses a single file — a
/// Desktop this process may not write (a low-integrity window, a folder the person does not
/// own, a read-only drive) — refuses the folder too, and it is better to ask where the PDFs
/// should go than to fail after the work.
///
/// # Errors
///
/// The root is not an existing folder, or a file cannot be written in it.
pub fn check_output_root(root: &Path) -> std::io::Result<()> {
    if !root.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} is not a folder", root.display()),
        ));
    }
    let probe = root.join(format!(".vn-personal-write-{}", std::process::id()));
    std::fs::write(&probe, b"vn-personal")?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// The folders worth offering when the one the person asked for refuses the write.
///
/// Both belong to the application, not to a guess: its own data folder, which survives a
/// restart, and the system's temporary folder, which is the one place a lowered-integrity
/// process can always write. Only the ones that answer a write test are offered.
#[must_use]
pub fn suggested_roots(paths: &Paths) -> Vec<String> {
    [
        paths.data_dir.join("pdf"),
        std::env::temp_dir().join("vn-personal-pdf"),
    ]
    .into_iter()
    .filter(|root| std::fs::create_dir_all(root).is_ok() && check_output_root(root).is_ok())
    .map(|root| root.display().to_string())
    .collect()
}

/// What one document produced.
struct Outcome {
    /// How many warnings the engine reported.
    warnings: usize,
    /// How many pages the PDF has.
    pages: usize,
}

/// One source, read and split into the parts the layout needs.
struct Prepared {
    /// The front matter the source declared.
    meta: Meta,
    /// The Markdown with its front matter removed.
    body: String,
    /// The images it names, by the name its HTML uses.
    images: CollectedImages,
    /// Its headings, in document order.
    headings: Vec<Heading>,
    /// The name to fall back on when the front matter has no title.
    fallback: String,
}

/// Read one Markdown file without laying it out.
fn prepare(
    source: &Path,
    options: &ConvertOptions,
    first: bool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Prepared> {
    let size = std::fs::metadata(source)
        .with_context(|| format!("could not read {}", source.display()))?
        .len();
    if size > MAX_MARKDOWN_BYTES {
        bail!(
            "{} is larger than the {} MiB limit",
            source.display(),
            MAX_MARKDOWN_BYTES / 1024 / 1024
        );
    }
    let text =
        std::fs::read_to_string(source).with_context(|| format!("could not read {}", source.display()))?;
    let text = text.trim_start_matches('\u{feff}');
    let (mut meta, body) = split_frontmatter(text);
    // The page's title and author are the book's, not the first file's, so they win over
    // the front matter when the person typed one. Later files keep their own.
    if first {
        if !options.title.trim().is_empty() {
            meta.title = Some(options.title.trim().to_owned());
        }
        if !options.author.trim().is_empty() {
            meta.author = Some(options.author.trim().to_owned());
        }
    }
    let (body, images) = collect_images(body, source, report)?;
    let headings = outline(body, &options.flow).headings;
    let fallback = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Documento")
        .to_owned();
    Ok(Prepared {
        meta,
        body: body.to_owned(),
        images,
        headings,
        fallback,
    })
}

/// Convert one Markdown file with the engine, and say how many pages it wrote.
///
/// The cutover's seam: `prepare` still reads the front matter, the images and the
/// headings, and everything after that is the model, the layout and the writer — no HTML,
/// no stylesheet and no text extracted from a finished page to find out where a heading
/// went.
///
/// # Errors
///
/// The file cannot be read, the Markdown nests too deep, or the document cannot be written.
pub fn convert_markdown(source: &Path, output: &Path, options: &ConvertOptions) -> anyhow::Result<usize> {
    let mut silent = |_entry: LogEntry| {};
    let part = prepare(source, options, true, &mut silent)?;
    render_parts(vec![part], output, options)
}

/// Lay the prepared documents out with the engine and write the PDF.
fn render_parts(parts: Vec<Prepared>, output: &Path, options: &ConvertOptions) -> anyhow::Result<usize> {
    let spec = options.template.spec();
    let frame = frame_of(options);
    let scale = scale_of(options, &spec);
    let palette = palette_of(&spec);
    let fonts = Faces::bundled()?;
    let metrics: &dyn Metrics = &fonts;

    let mut outline = Outline::default();
    for part in &parts {
        outline.headings.extend(part.headings.iter().cloned());
    }
    outline::number(&mut outline.headings, &options.flow);
    let meta = parts
        .iter()
        .find(|part| !part.meta.is_empty())
        .map(|part| part.meta.clone())
        .unwrap_or_default();
    let fallback = parts
        .first()
        .map_or_else(|| "Documento".to_owned(), |part| part.fallback.clone());

    let mut body: Vec<Block> = Vec::new();
    let mut images: BTreeMap<String, pdf::Image> = BTreeMap::new();
    let mut numbered = 0_usize;
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            body.push(Block::PageBreak);
        }
        let mut document = model::from_markdown(&part.body, &part.images.dimensions)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        numbered = number_headings(&mut document.blocks, &outline.headings, numbered);
        for (name, bytes) in &part.images.bytes {
            if let Base64OrRaw::Raw(bytes) = bytes
                && let Some(image) = decode_image(bytes)
            {
                images.insert(name.clone(), image);
            }
        }
        body.extend(document.blocks);
    }

    let cover = options.flow.cover.then(|| Block::Cover {
        title: meta
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| fallback.clone()),
        subtitle: meta.subtitle.clone(),
        author: meta.author.clone(),
        date: meta.date.clone(),
    });
    let mut front: Vec<Block> = cover.into_iter().collect();
    let wants_contents = options.flow.contents && !outline.is_empty();
    if wants_contents || !front.is_empty() {
        front.push(Block::Contents { rows: Vec::new() });
    }
    // One pass to learn where the headings land with the contents in place, then the
    // finished document with the numbers the first pass found.
    let mut draft = front.clone();
    draft.extend(body.iter().cloned());
    let first = lay_out(&draft, &frame, &scale, &palette, metrics);
    let rows = first.contents();
    if let Some(contents) = front.last_mut() {
        *contents = Block::Contents {
            rows: rows
                .into_iter()
                .map(|(title, page)| (title, Some(page)))
                .collect(),
        };
    }
    let mut document = front;
    if document.len() > 1 {
        document.push(Block::PageBreak);
    }
    document.extend(body.iter().cloned());
    let mut laid = lay_out(&document, &frame, &scale, &palette, metrics);
    let body_pages = lay_out(&body, &frame, &scale, &palette, metrics).len();
    let first_body = laid.len().saturating_sub(body_pages);
    furnish(
        &mut laid,
        &frame,
        &scale,
        &palette,
        metrics,
        first_body,
        options.flow.body_starts_at_one,
    );
    if !options.clickable_links {
        for page in &mut laid.pages {
            page.links.clear();
        }
    }
    let metadata = pdf::Metadata {
        title: meta
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| fallback.clone()),
        author: meta.author.clone().unwrap_or_default(),
    };
    let bytes = pdf::render(&laid, &frame, &fonts, &images, &metadata);
    if !bytes.starts_with(b"%PDF") {
        bail!("the writer produced no PDF for {}", output.display());
    }
    write_atomic(output, &bytes)?;
    Ok(laid.len())
}

/// Put the outline's numbers on the model's headings, in document order.
fn number_headings(blocks: &mut [Block], headings: &[Heading], mut next: usize) -> usize {
    for block in blocks {
        match block {
            Block::Heading { number, .. } => {
                if let Some(heading) = headings.get(next) {
                    *number = (!heading.number.is_empty()).then(|| heading.number.clone());
                    next += 1;
                }
            }
            Block::Quote(inner) => next = number_headings(inner, headings, next),
            Block::List { items, .. } => {
                for item in items {
                    next = number_headings(&mut item.blocks, headings, next);
                }
            }
            Block::Footnote { blocks, .. } => next = number_headings(blocks, headings, next),
            _ => {}
        }
    }
    next
}

/// The page, in points.
fn frame_of(options: &ConvertOptions) -> Frame {
    let (width, height) = options.paper.millimetres();
    let per_millimetre = 72.0 / 25.4;
    Frame {
        width: width * per_millimetre,
        height: height * per_millimetre,
        margin: f32::from(options.margin_mm) * per_millimetre,
    }
}

/// The type scale, from the template and the person's overrides.
fn scale_of(options: &ConvertOptions, spec: &Spec) -> Scale {
    let body = f32::from(options.font_size);
    Scale {
        body,
        leading: body * f32::from(options.leading_percent) / 100.0,
        h1: body * spec.typeface.h1,
        h2: body * spec.typeface.h2,
        h3: body * spec.typeface.h3,
        mono: body * spec.typeface.mono,
        paragraph: spec.typeface.para_pt,
        heading_before: spec.typeface.h2_before,
        heading_after: 5.0,
        justify: spec.flow.justified,
        section_break: spec.flow.section_break,
    }
}

/// The palette, from the template's colours.
fn palette_of(spec: &Spec) -> Palette {
    let colour = |hex: &str| {
        hex_rgb(hex).map_or(Palette::default().ink, |(red, green, blue)| {
            Colour::new(red, green, blue)
        })
    };
    Palette {
        ink: colour(spec.palette.ink),
        muted: colour(spec.palette.muted),
        accent: colour(spec.palette.accent),
        rule: colour(spec.palette.rule),
        code: colour(spec.palette.code),
        header: colour(spec.palette.tint),
    }
}

/// Decode an image into the RGB the writer embeds.
fn decode_image(bytes: &[u8]) -> Option<pdf::Image> {
    let image = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (width, height) = image.dimensions();
    Some(pdf::Image {
        width,
        height,
        rgb: image.into_raw(),
    })
}
/// Convert one Markdown file.
fn convert_one(
    source: &Path,
    output: &Path,
    options: &ConvertOptions,
    fonts: &BTreeMap<String, Base64OrRaw>,
    pool: &SharedFontPool,
    _cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Outcome> {
    let part = prepare(source, options, true, report)?;
    render_document(vec![part], output, options, fonts, pool, report)
}

/// Convert several Markdown files into one PDF, in the order given.
fn convert_sequence(
    sources: &[PathBuf],
    output: &Path,
    options: &ConvertOptions,
    fonts: &BTreeMap<String, Base64OrRaw>,
    pool: &SharedFontPool,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Outcome> {
    let mut parts = Vec::with_capacity(sources.len());
    for source in sources {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        report(LogEntry::Info(format!("[DOC] incluído: {}", source.display())));
        parts.push(prepare(source, options, parts.is_empty(), report)?);
    }
    render_document(parts, output, options, fonts, pool, report)
}

/// Lay the prepared documents out as one book and write it.
fn render_document(
    parts: Vec<Prepared>,
    output: &Path,
    options: &ConvertOptions,
    fonts: &BTreeMap<String, Base64OrRaw>,
    pool: &SharedFontPool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Outcome> {
    let markdown = parts
        .iter()
        .map(|part| part.body.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    // One outline for the whole book: the counter runs across the files, so the second
    // document's first chapter is not the first document's first chapter again.
    let mut outline = Outline::default();
    let mut bounds = Vec::with_capacity(parts.len());
    for part in &parts {
        let start = outline.headings.len();
        outline.headings.extend(part.headings.iter().cloned());
        bounds.push((start, outline.headings.len()));
    }
    outline::number(&mut outline.headings, &options.flow);
    let meta = parts
        .iter()
        .find(|part| !part.meta.is_empty())
        .map(|part| part.meta.clone())
        .unwrap_or_default();
    let fallback = parts
        .first()
        .map(|part| part.fallback.clone())
        .unwrap_or_else(|| "Documento".to_owned());
    let cover = options.flow.cover.then(|| html::cover(&meta, &fallback));
    let cover_pages = usize::from(cover.is_some());

    let mut body_html = String::new();
    let mut images: BTreeMap<String, Base64OrRaw> = BTreeMap::new();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            // Every document after the first opens a page. The section break inside a
            // report skips this boundary because its first heading is not a later section.
            body_html.push_str("<div class=\"doc-break\"></div>");
        }
        if !options.flow.cover {
            body_html.push_str(&html::title_block(&part.meta, &part.fallback));
        }
        let (start, end) = bounds[index];
        let part_outline = Outline {
            headings: outline.headings[start..end].to_vec(),
        };
        let mut part_html = html::render_body(&part.body, options, &part.images.dimensions, &part_outline);
        // Two files may both name `figure.png`. The key the engine sees is namespaced, so
        // the second file's image cannot replace the first one's.
        for (destination, bytes) in part.images.bytes {
            let namespaced = format!("doc{index}/{destination}");
            part_html = part_html.replace(
                &format!("src=\"{destination}\""),
                &format!("src=\"{namespaced}\""),
            );
            images.insert(namespaced, bytes);
        }
        body_html.push_str(&part_html);
    }

    let mut warnings: Vec<PdfWarnMsg> = Vec::new();
    let mut contents = if options.flow.contents && !outline.is_empty() {
        Some(html::contents(&outline, options, None))
    } else {
        None
    };
    let toc_pages = contents.as_ref().map_or(0, |contents| contents.pages);
    let mut pages: Vec<Option<usize>> = vec![None; outline.headings.len()];

    // Pass one: the cover and the body, without the contents. The headings land on the
    // pages they will land on in the finished document once the contents' fixed number of
    // pages is added, because the contents is built to occupy exactly `toc_pages`.
    if contents.is_some() {
        let draft = html::assemble(cover.as_deref(), None, &body_html, options);
        // The draft exists only to find the headings: its warnings would be the same ones
        // the finished document reports, so they are thrown away rather than counted twice.
        let mut draft_warnings = Vec::new();
        let document = layout(&draft, &images, fonts, options, pool, &mut draft_warnings)?;
        pages = locate(&document, &outline, cover_pages)
            .into_iter()
            .map(|page| page.map(|page| page + toc_pages))
            .collect();
    }
    let body_start = cover_pages + toc_pages;
    let printed: Vec<Option<usize>> = pages
        .iter()
        .map(|page| {
            page.map(|page| {
                if options.flow.body_starts_at_one {
                    page.saturating_sub(body_start) + 1
                } else {
                    page + 1
                }
            })
        })
        .collect();

    // Pass two: the finished document, with the contents carrying the numbers pass one
    // found. The number column was reserved in pass one, so the body lands identically.
    contents = contents.map(|contents| {
        let mut numbered = html::contents(&outline, options, Some(&printed));
        numbered.pages = contents.pages;
        numbered
    });
    let document_html = html::assemble(
        cover.as_deref(),
        contents.as_ref().map(|contents| contents.html.as_str()),
        &body_html,
        options,
    );
    let mut document = layout(&document_html, &images, fonts, options, pool, &mut warnings)?;
    let title = meta
        .title
        .clone()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| fallback.clone());
    document.metadata.info.document_title = title.clone();
    document.metadata.info.author = meta.author.clone().unwrap_or_default();
    document.metadata.info.creator = "vn-personal".to_owned();
    document.metadata.info.producer = "vn-personal".to_owned();

    let plan = PagePlan::new(
        document.pages.len(),
        body_start,
        &outline,
        &pages,
        options.flow.body_starts_at_one,
    );
    let unfurnished = furniture::draw(&mut document, options, &meta, &title, &plan);
    if unfurnished > 0 {
        report(LogEntry::Info(format!(
            "[DOC] {}: o texto não pôde ser numerado ({unfurnished} página(s))",
            output.display()
        )));
    }
    if options.clickable_links {
        add_links(&mut document, &collect_links(&markdown));
    }
    let pages = document.pages.len();
    let mut save_warnings: Vec<PdfWarnMsg> = Vec::new();
    let bytes = document.save(&PdfSaveOptions::default(), &mut save_warnings);
    if bytes.len() < 32 || !bytes.starts_with(b"%PDF") {
        bail!("the PDF engine produced no PDF for {}", output.display());
    }
    write_atomic(output, &bytes)?;
    Ok(Outcome {
        warnings: warnings.len() + save_warnings.len() + unfurnished,
        pages,
    })
}

/// Lay one HTML document out.
fn layout(
    document: &str,
    images: &BTreeMap<String, Base64OrRaw>,
    fonts: &BTreeMap<String, Base64OrRaw>,
    options: &ConvertOptions,
    pool: &SharedFontPool,
    warnings: &mut Vec<PdfWarnMsg>,
) -> anyhow::Result<PdfDocument> {
    PdfDocument::from_html_with_cache(
        document,
        images,
        fonts,
        &page_options(options),
        warnings,
        Some(pool.clone()),
    )
    .map_err(|error| anyhow::anyhow!("the PDF engine refused the document: {error}"))
}

/// The page each heading landed on, in the order the headings appear.
///
/// A heading is found by its words, and by its number when the template prints one; a
/// heading that wraps is matched by the first line it leaves on the page.
fn locate(document: &PdfDocument, outline: &Outline, skip: usize) -> Vec<Option<usize>> {
    let pages = document.extract_text_boxes();
    let mut found = vec![None; outline.headings.len()];
    for (index, page) in pages.iter().enumerate().skip(skip) {
        for line in &page.lines {
            let text = normalise(
                &line
                    .words
                    .iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            for (position, heading) in outline.headings.iter().enumerate() {
                if found[position].is_some() {
                    continue;
                }
                let wanted = normalise(&heading.text);
                if wanted.is_empty() {
                    continue;
                }
                let numbered = if heading.number.is_empty() {
                    wanted.clone()
                } else {
                    format!("{} {wanted}", heading.number)
                };
                let wrapped = text.chars().count() >= 24 && numbered.starts_with(&text);
                if text == numbered || text == wanted || wrapped {
                    found[position] = Some(index);
                }
            }
        }
    }
    found
}

/// A line of text, case-folded and with its runs of whitespace collapsed.
fn normalise(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Write a file through a sibling temporary file, then rename it.
fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = path.parent().context("the output has no folder")?;
    let temporary = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("output")
    ));
    std::fs::write(&temporary, bytes).with_context(|| format!("could not write {}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .with_context(|| format!("could not move {} into place", path.display()))?;
    Ok(())
}

/// Every Markdown file under a path, sorted so a run is reproducible.
fn collect_markdown(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    if root.is_file() {
        if is_markdown(root) {
            found.push(root.to_path_buf());
        }
        return Ok(found);
    }
    walk(root, &mut found, 0)?;
    found.sort();
    Ok(found)
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>, depth: usize) -> anyhow::Result<()> {
    if depth > 6 {
        return Ok(());
    }
    let entries =
        std::fs::read_dir(folder).with_context(|| format!("could not list {}", folder.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, found, depth + 1)?;
        } else if is_markdown(&path) {
            found.push(path);
        }
    }
    Ok(())
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        })
}

/// The faces this application ships, by the name the stylesheet uses.
fn font_files() -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    files.insert("Inter".to_owned(), INTER.to_vec());
    files.insert("Inter SemiBold".to_owned(), INTER_SEMIBOLD.to_vec());
    files.insert("JetBrains Mono".to_owned(), JETBRAINS.to_vec());
    files
}

/// The same faces, in the form the layout engine takes them.
fn font_map(files: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Base64OrRaw> {
    files
        .iter()
        .map(|(name, bytes)| (name.clone(), Base64OrRaw::Raw(bytes.clone())))
        .collect()
}

/// The images a document names: the bytes to embed and the size to draw them at.
struct CollectedImages {
    bytes: BTreeMap<String, Base64OrRaw>,
    dimensions: BTreeMap<String, (u32, u32)>,
}

/// Read every local image a document names, keyed by the name the HTML uses.
fn collect_images<'a>(
    markdown: &'a str,
    source: &Path,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<(&'a str, CollectedImages)> {
    let mut images = BTreeMap::new();
    let mut dimensions = BTreeMap::new();
    let base = source.parent().unwrap_or(source);
    let parser = Parser::new_ext(markdown, html::markdown_options()).filter_map(|event| {
        if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { dest_url, .. }) = event {
            Some(dest_url.to_string())
        } else {
            None
        }
    });
    for destination in parser {
        if destination.starts_with("http://")
            || destination.starts_with("https://")
            || destination.starts_with("data:")
        {
            continue;
        }
        let relative = Path::new(&destination);
        if relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            report(LogEntry::Info(format!(
                "[DOC] ignoring image outside the folder: {destination}"
            )));
            continue;
        }
        let path = base.join(relative);
        let Ok(metadata) = std::fs::metadata(&path) else {
            report(LogEntry::Info(format!(
                "[DOC] image not found: {}",
                path.display()
            )));
            continue;
        };
        if metadata.len() > MAX_IMAGE_BYTES {
            report(LogEntry::Info(format!(
                "[DOC] image is too large: {}",
                path.display()
            )));
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(size) = image_size(&bytes) {
                dimensions.insert(destination.clone(), size);
            } else {
                report(LogEntry::Info(format!(
                    "[DOC] image could not be measured: {}",
                    path.display()
                )));
            }
            images.insert(destination, Base64OrRaw::Raw(bytes));
        }
    }
    Ok((
        markdown,
        CollectedImages {
            bytes: images,
            dimensions,
        },
    ))
}

/// The width and height to draw an image at, capped to the text column.
fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (600.0 / width as f32).min(1.0);
    let width = (width as f32 * scale).round().max(1.0) as u32;
    let height = (height as f32 * scale).round().max(1.0) as u32;
    Some((width, height))
}

/// The page setup the layout engine uses.
///
/// The engine's own counter and margin boxes stay off: the furniture is drawn by
/// [`furniture`], in the template's colours and with the body's own numbering. Leaving
/// `show_page_numbers` on would print the engine's English "Page N of M" as well.
fn page_options(options: &ConvertOptions) -> GeneratePdfOptions {
    let (width, height) = options.paper.millimetres();
    let margin = f32::from(options.margin_mm);
    GeneratePdfOptions {
        page_width: Some(width),
        page_height: Some(height),
        margin_top: Some(margin),
        margin_right: Some(margin),
        margin_bottom: Some(margin),
        margin_left: Some(margin),
        show_page_numbers: Some(false),
        header_text: None,
        footer_text: None,
        skip_first_page: Some(false),
    }
}

/// The links the Markdown names, as (label, address).
///
/// The label is the words a reader sees; only an absolute address (`http`, `https`,
/// `mailto`) can become a PDF link, because a relative one has no page to open.
fn collect_links(markdown: &str) -> Vec<(String, String)> {
    let mut links = Vec::new();
    let mut current: Option<(String, String)> = None;
    for event in Parser::new_ext(markdown, html::markdown_options()) {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                current = Some((String::new(), dest_url.to_string()));
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((label, _)) = current.as_mut() {
                    label.push_str(&text);
                }
            }
            Event::End(TagEnd::Link) => {
                if let Some((label, url)) = current.take() {
                    let label = label.trim().to_owned();
                    if !label.is_empty()
                        && let Some(address) = link_address(&url)
                    {
                        links.push((label, address));
                    }
                }
            }
            _ => {}
        }
    }
    links
}

/// The address a clickable link should open, when the destination can open one.
///
/// An absolute `http`, `https` or `mailto` address is taken as it is; a bare address such
/// as `l.pintoarandas@arts.ac.uk` — which is how a CV writes an email — becomes `mailto:`,
/// because that is what a reader means by clicking it. A relative page has no address to
/// open and stays plain text.
fn link_address(destination: &str) -> Option<String> {
    let destination = destination.trim();
    if destination.starts_with("http://")
        || destination.starts_with("https://")
        || destination.starts_with("mailto:")
    {
        return Some(destination.to_owned());
    }
    let (local, domain) = destination.split_once('@')?;
    let looks_like_email = !local.is_empty()
        && domain.contains('.')
        && !destination.contains('/')
        && !destination.chars().any(char::is_whitespace);
    looks_like_email.then(|| format!("mailto:{destination}"))
}

/// Add a clickable rectangle over every link label the PDF actually drew.
///
/// The layout engine does not emit link annotations, but it does know where each word
/// landed. The label is matched word by word, and the rectangle is the union of the words'
/// boxes, flipped from the top-left space of the extraction into the bottom-left space of
/// a PDF annotation. A label used for two different addresses is left unlinked: one of the
/// two would be wrong, and a wrong link is worse than plain text.
fn add_links(document: &mut PdfDocument, links: &[(String, String)]) {
    use std::collections::{BTreeMap, BTreeSet};

    let mut addresses: BTreeMap<&str, &str> = BTreeMap::new();
    let mut ambiguous: BTreeSet<&str> = BTreeSet::new();
    for (label, url) in links {
        match addresses.get(label.as_str()) {
            Some(existing) if *existing != url.as_str() => {
                ambiguous.insert(label.as_str());
            }
            Some(_) => {}
            None => {
                addresses.insert(label.as_str(), url.as_str());
            }
        }
    }
    for label in ambiguous {
        addresses.remove(label);
    }
    if addresses.is_empty() {
        return;
    }

    let pages = document.extract_text_boxes();
    for (index, page) in pages.iter().enumerate() {
        let Some(target) = document.pages.get_mut(index) else {
            continue;
        };
        for (label, url) in &addresses {
            let wanted: Vec<&str> = label.split_whitespace().collect();
            if wanted.is_empty() {
                continue;
            }
            for line in &page.lines {
                let mut start = 0;
                while start + wanted.len() <= line.words.len() {
                    let words = &line.words[start..start + wanted.len()];
                    let same = wanted
                        .iter()
                        .zip(words)
                        .all(|(left, word)| trim_word(left).eq_ignore_ascii_case(trim_word(&word.text)));
                    if !same {
                        start += 1;
                        continue;
                    }
                    let mut bbox = words[0].bbox;
                    for word in &words[1..] {
                        bbox[0] = bbox[0].min(word.bbox[0]);
                        bbox[1] = bbox[1].min(word.bbox[1]);
                        bbox[2] = bbox[2].max(word.bbox[2]);
                        bbox[3] = bbox[3].max(word.bbox[3]);
                    }
                    let rect = Rect::from_xywh(
                        Pt(bbox[0]),
                        Pt(page.height - bbox[3]),
                        Pt(bbox[2] - bbox[0]),
                        Pt(bbox[3] - bbox[1]),
                    );
                    target.ops.push(Op::LinkAnnotation {
                        link: LinkAnnotation::new(rect, Actions::uri((*url).to_owned()), None, None, None),
                    });
                    start += wanted.len();
                }
            }
        }
    }
}

/// A word without the punctuation a line of prose puts around it.
fn trim_word(text: &str) -> &str {
    text.trim_matches(|character: char| {
        character.is_whitespace()
            || matches!(
                character,
                ',' | '.' | ';' | ':' | '(' | ')' | '[' | ']' | '"' | '\''
            )
    })
}

/// The name a sequence takes from its first document.
fn stem_of(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or("documento")
        .to_owned()
}

/// A folder-safe timestamp for the output folder.
fn folder_stamp() -> String {
    let raw = vn_core::time::format_unix(store::now_unix());
    raw.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect()
}

/// The paper size a label maps to.
#[must_use]
pub fn paper_from_label(label: &str) -> Paper {
    match label.to_ascii_lowercase().as_str() {
        "letter" | "us-letter" => Paper::Letter,
        _ => Paper::A4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_converts_a_markdown_file_end_to_end() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/cutover");
        std::fs::create_dir_all(&root).expect("a folder");
        let source = root.join("sample.md");
        std::fs::write(
            &source,
            "# Um\n\nTexto com ação e coração.\n\n## Dois\n\nMais texto.\n",
        )
        .expect("written");
        let output = root.join("sample.pdf");
        let pages = super::convert_markdown(&source, &output, &ConvertOptions::default())
            .expect("the engine converts");
        assert!(pages >= 1, "{pages} pages");
        let bytes = std::fs::read(&output).expect("a PDF");
        assert!(bytes.starts_with(b"%PDF"), "no header");
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).expect("hayro parses it");
        let pages = pdf.pages();
        assert!(!pages.is_empty(), "no page");
    }
    use vnp_core::docproc::Template;

    fn a_folder() -> tempfile::TempDir {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        tempfile::Builder::new()
            .prefix("vn-personal-docproc-")
            .tempdir_in(&root)
            .expect("a temporary directory")
    }

    /// Convert one document and hand back its PDF bytes.
    fn convert_markdown(markdown: &str, options: &ConvertOptions) -> (tempfile::TempDir, Vec<u8>) {
        let directory = a_folder();
        let source = directory.path().join("note.md");
        std::fs::write(&source, markdown).expect("a markdown file");
        let paths = Paths::resolve(None, None);
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: LogEntry| {};
        let report = convert(
            &paths,
            &[source.display().to_string()],
            directory.path(),
            options,
            &cancel,
            &mut quiet,
        )
        .expect("a convertible document");
        let bytes = std::fs::read(&report.files[0].output).expect("the PDF");
        (directory, bytes)
    }

    /// The text of every page, one string per page.
    fn page_texts(bytes: &[u8]) -> Vec<String> {
        let mut warnings = Vec::new();
        let document = PdfDocument::parse(bytes, &printpdf::PdfParseOptions::default(), &mut warnings)
            .expect("a readable PDF");
        document
            .extract_text_boxes()
            .iter()
            .map(|page| {
                page.lines
                    .iter()
                    .map(|line| {
                        line.words
                            .iter()
                            .map(|word| word.text.as_str())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .collect()
    }

    const REPORT_SOURCE: &str = "---\ntitle: Relatório Anual\nauthor: L. Arandas\n\
                                 date: 2026-12-06\n---\n\n# Introdução\n\nUm parágrafo.\n\n\
                                 # Método\n\nOutro parágrafo.\n";

    #[test]
    fn the_output_folder_is_created_and_then_must_take_a_file() {
        let directory = a_folder();
        let output = directory.path().join("output");
        assert!(!output.exists());
        assert!(prepare_output_root(&output).is_ok());
        assert!(output.is_dir(), "the folder is made on the first run");

        let file = directory.path().join("not-a-folder");
        std::fs::write(&file, b"x").expect("a file");
        assert!(
            prepare_output_root(&file).is_err(),
            "a file cannot become the output folder"
        );
    }

    #[test]
    fn the_write_test_names_a_folder_that_cannot_take_a_file() {
        let directory = a_folder();
        assert!(check_output_root(directory.path()).is_ok());

        let file = directory.path().join("a-file");
        std::fs::write(&file, b"x").expect("a file");
        assert!(
            check_output_root(&file).is_err(),
            "a file cannot be used as an output folder"
        );
        let missing = directory.path().join("not-there");
        assert!(
            check_output_root(&missing).is_err(),
            "a folder that does not exist is not silently created by the test"
        );
    }

    #[test]
    fn the_links_a_document_names_are_the_absolute_ones() {
        let markdown = "A [site](https://example.com/) and [mail](mailto:a@b.test), \
                        and a bare [address](l.pintoarandas@arts.ac.uk), \
                        but [local](#award) is not a page.";
        let links = collect_links(markdown);
        assert_eq!(
            links,
            vec![
                ("site".to_owned(), "https://example.com/".to_owned()),
                ("mail".to_owned(), "mailto:a@b.test".to_owned()),
                (
                    "address".to_owned(),
                    "mailto:l.pintoarandas@arts.ac.uk".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn the_layout_engine_never_draws_its_own_english_counter() {
        let options = ConvertOptions::default();
        let page = page_options(&options);
        assert_eq!(page.show_page_numbers, Some(false));
        assert!(page.header_text.is_none(), "the header is drawn by us");
        assert!(page.footer_text.is_none(), "the footer is drawn by us");
    }

    #[test]
    fn a_link_becomes_a_clickable_rectangle_and_the_switch_removes_it() {
        let directory = a_folder();
        let source = directory.path().join("note.md");
        std::fs::write(
            &source,
            "A [site](https://example.com/) and [Google Scholar](https://scholar.example/) \
             and [E-mail](mailto:a@b.test).\n",
        )
        .expect("a markdown file");
        let paths = Paths::resolve(None, None);
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: LogEntry| {};

        let with_links = ConvertOptions::default();
        let report = convert(
            &paths,
            &[source.display().to_string()],
            directory.path(),
            &with_links,
            &cancel,
            &mut quiet,
        )
        .expect("a convertible document");
        let bytes = std::fs::read(&report.files[0].output).expect("the PDF");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/URI"), "the link annotations are written");
        for url in [
            "https://example.com/",
            "https://scholar.example/",
            "mailto:a@b.test",
        ] {
            assert!(text.contains(url), "the annotation for {url} is written");
        }

        let without_links = ConvertOptions {
            clickable_links: false,
            ..ConvertOptions::default()
        };
        let report = convert(
            &paths,
            &[source.display().to_string()],
            directory.path(),
            &without_links,
            &cancel,
            &mut quiet,
        )
        .expect("a convertible document");
        let bytes = std::fs::read(&report.files[0].output).expect("the PDF");
        assert!(
            !String::from_utf8_lossy(&bytes).contains("/URI"),
            "the switch removes the annotation"
        );
    }

    #[test]
    fn a_report_opens_on_a_cover_and_a_contents_page() {
        let options = ConvertOptions::for_template(Template::Report);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        assert!(pages.len() >= 3, "cover, contents and one body page");
        assert!(pages[0].contains("Relatório Anual"), "{}", pages[0]);
        assert!(
            !pages[0].contains("Introdução"),
            "the cover carries no body: {}",
            pages[0]
        );
        assert!(pages[1].contains("Índice"), "{}", pages[1]);
    }

    #[test]
    fn the_contents_names_the_page_each_section_landed_on() {
        let options = ConvertOptions::for_template(Template::Report);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        let body: Vec<usize> = pages
            .iter()
            .enumerate()
            .filter(|(index, page)| *index >= 2 && page.contains("Introdução"))
            .map(|(index, _)| index)
            .collect();
        let Some(first) = body.first() else {
            panic!("the body page was found");
        };
        let printed = *first - 1;
        let contents = pages[1].clone();
        // The layout engine's extractor glues the two ends of a flex row into one word,
        // so the check ignores the space between a title and its page number.
        let compact = contents.replace(' ', "");
        assert!(
            compact.contains(&format!("Introdução{printed}")),
            "contents say {contents:?}, heading is on printed page {printed}"
        );
    }

    #[test]
    fn the_body_is_numbered_from_one_and_never_in_english() {
        let options = ConvertOptions::for_template(Template::Report);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        let body = pages.iter().skip(2).cloned().collect::<Vec<_>>();
        assert!(
            body.iter().any(|page| page.contains("1 / 2")),
            "the first body page says 1 / 2: {body:?}"
        );
        for page in &pages {
            assert!(!page.contains("Page "), "the English counter is gone: {page:?}");
        }
        assert!(
            !pages[0].contains(" / 2"),
            "the cover is not numbered: {:?}",
            pages[0]
        );
        assert!(
            !pages[1].contains(" / 2"),
            "the contents is not numbered: {:?}",
            pages[1]
        );
    }

    #[test]
    fn the_report_starts_each_section_on_a_new_page_and_a_reading_document_does_not() {
        let report = ConvertOptions::for_template(Template::Report);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &report);
        let pages = page_texts(&bytes);
        let with_introduction = pages
            .iter()
            .enumerate()
            .skip(2)
            .find(|(_, page)| page.contains("Introdução"))
            .map(|(index, _)| index);
        let with_method = pages
            .iter()
            .enumerate()
            .skip(2)
            .find(|(_, page)| page.contains("Método"))
            .map(|(index, _)| index);
        assert!(
            with_introduction.is_some() && with_method.is_some(),
            "both sections are in the PDF"
        );
        assert_ne!(
            with_introduction, with_method,
            "each section of a report opens a page"
        );

        let folio = ConvertOptions::for_template(Template::Folio);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &folio);
        let pages = page_texts(&bytes);
        assert!(
            pages[0].contains("Introdução"),
            "the reading document opens on the text: {:?}",
            pages[0]
        );
        assert!(
            !pages.iter().any(|page| page.contains("Índice")),
            "and has no contents page"
        );
    }

    #[test]
    fn a_reading_document_numbers_its_pages_from_the_first_one() {
        let options = ConvertOptions::for_template(Template::Folio);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        assert!(
            pages[0].contains("1 / "),
            "the first page is page one: {:?}",
            pages[0]
        );
    }

    #[test]
    fn a_reading_document_keeps_its_title_block() {
        let options = ConvertOptions::for_template(Template::Folio);
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        assert!(pages[0].contains("Relatório Anual"), "{:?}", pages[0]);
    }

    #[test]
    fn a_conversion_reports_how_many_pages_it_wrote() {
        let options = ConvertOptions::for_template(Template::Report);
        let directory = a_folder();
        let source = directory.path().join("note.md");
        std::fs::write(&source, REPORT_SOURCE).expect("a markdown file");
        let paths = Paths::resolve(None, None);
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: LogEntry| {};
        let report = convert(
            &paths,
            &[source.display().to_string()],
            directory.path(),
            &options,
            &cancel,
            &mut quiet,
        )
        .expect("a convertible document");
        let bytes = std::fs::read(&report.files[0].output).expect("the PDF");
        assert_eq!(report.files[0].pages, page_texts(&bytes).len());
    }

    #[test]
    fn only_markdown_files_are_collected() {
        let directory = a_folder();
        std::fs::write(directory.path().join("a.md"), "# A").expect("a");
        std::fs::write(directory.path().join("b.txt"), "b").expect("b");
        std::fs::create_dir_all(directory.path().join("sub")).expect("sub");
        std::fs::write(directory.path().join("sub").join("c.markdown"), "# C").expect("c");
        let found = collect_markdown(directory.path()).expect("the walk");
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn the_typed_title_and_author_reach_the_cover() {
        let options = ConvertOptions {
            title: "Portfólio 2026".to_owned(),
            author: "Ana Silva".to_owned(),
            ..ConvertOptions::for_template(Template::Report)
        };
        let (_directory, bytes) = convert_markdown(REPORT_SOURCE, &options);
        let pages = page_texts(&bytes);
        assert!(pages[0].contains("Portfólio 2026"), "{:?}", pages[0]);
        assert!(pages[0].contains("Ana Silva"), "{:?}", pages[0]);
    }

    #[test]
    fn a_sequence_is_one_pdf_with_the_numbers_running_on() {
        let options = ConvertOptions::for_template(Template::Report);
        let directory = a_folder();
        let first = directory.path().join("primeiro.md");
        let second = directory.path().join("segundo.md");
        std::fs::write(
            &first,
            "---\ntitle: Primeiro Livro\n---\n\n# Primeiro\n\nUm parágrafo.\n",
        )
        .expect("the first file");
        std::fs::write(&second, "# Segundo\n\nOutro parágrafo.\n").expect("the second file");
        let paths = Paths::resolve(None, None);
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: LogEntry| {};
        let report = convert(
            &paths,
            &[first.display().to_string(), second.display().to_string()],
            directory.path(),
            &options,
            &cancel,
            &mut quiet,
        )
        .expect("a convertible sequence");
        assert_eq!(report.files.len(), 1, "a sequence is one PDF");
        let bytes = std::fs::read(&report.files[0].output).expect("the PDF");
        let pages = page_texts(&bytes);
        assert!(pages[0].contains("Primeiro Livro"), "{:?}", pages[0]);
        assert!(
            pages[1].contains("Segundo"),
            "the contents lists both files: {:?}",
            pages[1]
        );
        assert!(
            pages.iter().any(|page| page.contains("2 Segundo")),
            "the second document continues the numbering: {pages:?}"
        );
        assert_eq!(report.files[0].pages, pages.len());
    }

    #[test]
    fn a_line_of_a_heading_is_normalised_before_it_is_compared() {
        assert_eq!(normalise("  Um   Parágrafo "), "um parágrafo");
    }
}
