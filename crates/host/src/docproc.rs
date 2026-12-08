//! Markdown to PDF, in process.
//!
//! The converter is `pulldown-cmark` for the Markdown and this workspace's own engine for
//! the page: the events become a typed document, the document is laid out — cover, contents,
//! furniture, line breaks and pages — and the layout is written as a linear PDF. No HTML, no
//! stylesheet, no layout engine that has to be asked afterwards where it put a heading, and
//! no `printpdf`. No pandoc, no TeX, no container.

mod font;
mod outline;
pub mod pdf;

pub use font::Faces;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, bail};
use pulldown_cmark::{Options, Parser};
use vn_core::output::LogEntry;
use vnp_core::docproc::Spec;
use vnp_core::docproc::hex_rgb;
use vnp_core::docproc::layout::{Colour, Frame, Layout, Metrics, Palette, Scale, furnish, layout as lay_out};
use vnp_core::docproc::model::{self, Block};
use vnp_core::docproc::{ConvertOptions, ConvertReport, ConvertedFile, Paper};

use crate::paths::Paths;
use crate::store;

use outline::{Heading, Meta, Outline, outline, split_frontmatter};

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
            let outcome = convert_one(&source, &output, options, cancel, report)?;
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
        let outcome = convert_sequence(&sources, &output, options, cancel, report)?;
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
    /// The images it names, by the name the Markdown uses.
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
    let images = collect_images(body, source, report)?;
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
/// `prepare` reads the front matter, the images and the headings; everything after that is
/// the model, the layout and the writer — no HTML, no stylesheet and no text extracted from
/// a finished page to find out where a heading went.
///
/// # Errors
///
/// The file cannot be read, the Markdown nests too deep, or the document cannot be written.
pub fn convert_markdown(source: &Path, output: &Path, options: &ConvertOptions) -> anyhow::Result<usize> {
    let mut silent = |_entry: LogEntry| {};
    let part = prepare(source, options, true, &mut silent)?;
    render_parts(vec![part], output, options)
}

/// A document laid out and ready to be written.
struct Composed {
    /// The pages and everything on them.
    layout: Layout,
    /// The frame the layout was computed in.
    frame: Frame,
    /// The faces the writer embeds and its glyph map reads.
    fonts: Faces,
    /// The images the document names, decoded.
    images: BTreeMap<String, pdf::Image>,
    /// What the document says about itself.
    metadata: pdf::Metadata,
}

/// Lay the prepared documents out as one book.
fn compose(parts: Vec<Prepared>, options: &ConvertOptions) -> anyhow::Result<Composed> {
    let spec = options.template.spec();
    let frame = frame_of(options);
    let scale = scale_of(options, &spec);
    let palette = palette_of(&spec, options);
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
            if let Some(image) = decode_image(bytes) {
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
    let mut front: Vec<Block> = match cover {
        Some(cover) => vec![cover],
        // The reading template has no cover, so its front matter is a title block above the
        // first page's prose instead of a page of its own.
        None if !meta.is_empty() => vec![Block::Title {
            title: meta
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| fallback.clone()),
            subtitle: meta.subtitle.clone(),
            author: meta.author.clone(),
            date: meta.date.clone(),
        }],
        None => Vec::new(),
    };
    // The body's own layout: where its headings land is what the contents page prints, and
    // nothing in the front matter can move a body page, so this is the only pass the body
    // needs.
    let body_layout = lay_out(&body, &frame, &scale, &palette, metrics);
    let depth = options.flow.contents_depth.max(1);
    let rows = body_layout.contents(depth);
    let wants_contents = options.flow.contents && !rows.is_empty();
    if wants_contents {
        // Provisional rows: the titles and the body's own page numbers reserve the number
        // column, so the contents takes the same number of pages it will take when the
        // numbers are the ones the reader sees.
        front.push(Block::Contents {
            rows: rows
                .iter()
                .map(|(title, page)| (title.clone(), Some(*page)))
                .collect(),
        });
    }
    // The pages before the body: a cover owns one, the contents own theirs, and a title
    // block shares the first page with the prose.
    let front_pages = match front.last() {
        Some(Block::Title { .. }) => 0,
        _ => lay_out(&front, &frame, &scale, &palette, metrics).len(),
    };
    if wants_contents {
        let printed = rows
            .into_iter()
            .map(|(title, page)| {
                let page = if options.flow.body_starts_at_one {
                    page
                } else {
                    page + front_pages
                };
                (title, Some(page))
            })
            .collect();
        if let Some(Block::Contents { rows: slot }) = front.last_mut() {
            *slot = printed;
        }
    }
    let mut document = front;
    if front_pages > 0 {
        document.push(Block::PageBreak);
    }
    document.extend(body);
    let mut laid = lay_out(&document, &frame, &scale, &palette, metrics);
    if options.page_numbers {
        furnish(
            &mut laid,
            &frame,
            &scale,
            &palette,
            metrics,
            front_pages,
            options.flow.body_starts_at_one,
        );
    }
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
    Ok(Composed {
        layout: laid,
        frame,
        fonts,
        images,
        metadata,
    })
}

/// Lay the prepared documents out with the engine and write the PDF.
fn render_parts(parts: Vec<Prepared>, output: &Path, options: &ConvertOptions) -> anyhow::Result<usize> {
    let composed = compose(parts, options)?;
    let bytes = pdf::render(
        &composed.layout,
        &composed.frame,
        &composed.fonts,
        &composed.images,
        &composed.metadata,
    );
    if !bytes.starts_with(b"%PDF") {
        bail!("the writer produced no PDF for {}", output.display());
    }
    write_atomic(output, &bytes)?;
    Ok(composed.layout.len())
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
        title: body * spec.typeface.title,
        subtitle: body * spec.typeface.subtitle,
        byline: body * spec.typeface.byline,
        eyebrow: body * spec.typeface.eyebrow,
        paragraph: spec.typeface.para_pt,
        heading_before: spec.typeface.h2_before,
        heading_after: 5.0,
        justify: spec.flow.justified,
        section_break: spec.flow.section_break,
    }
}

/// The palette, from the template's colours and the person's link colour.
fn palette_of(spec: &Spec, options: &ConvertOptions) -> Palette {
    let colour = |hex: &str| {
        hex_rgb(hex).map_or(Palette::default().ink, |(red, green, blue)| {
            Colour::new(red, green, blue)
        })
    };
    Palette {
        ink: colour(spec.palette.ink),
        muted: colour(spec.palette.muted),
        accent: colour(spec.palette.accent),
        link: colour(options.link_colour.hex()),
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
    _cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Outcome> {
    let part = prepare(source, options, true, report)?;
    let pages = render_parts(vec![part], output, options)?;
    Ok(Outcome { warnings: 0, pages })
}

/// Convert several Markdown files into one PDF, in the order given.
fn convert_sequence(
    sources: &[PathBuf],
    output: &Path,
    options: &ConvertOptions,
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
    let pages = render_parts(parts, output, options)?;
    Ok(Outcome { warnings: 0, pages })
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

/// The images a document names: the bytes to embed and the size to draw them at.
struct CollectedImages {
    bytes: BTreeMap<String, Vec<u8>>,
    dimensions: BTreeMap<String, (u32, u32)>,
}

/// The Markdown extensions the converter accepts, the same set the model is built with.
fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options
}

/// Read every local image a document names, by the name the Markdown uses.
fn collect_images(
    markdown: &str,
    source: &Path,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<CollectedImages> {
    let mut images = BTreeMap::new();
    let mut dimensions = BTreeMap::new();
    let base = source.parent().unwrap_or(source);
    let parser = Parser::new_ext(markdown, markdown_options()).filter_map(|event| {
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
            images.insert(destination, bytes);
        }
    }
    Ok(CollectedImages {
        bytes: images,
        dimensions,
    })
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

    /// Lay one document out without writing it, so a test can read the pages it produced.
    fn laid_out(markdown: &str, options: &ConvertOptions) -> (Composed, tempfile::TempDir) {
        let directory = a_folder();
        let source = directory.path().join("note.md");
        std::fs::write(&source, markdown).expect("a markdown file");
        let mut quiet = |_: LogEntry| {};
        let part = prepare(&source, options, true, &mut quiet).expect("the document is read");
        let composed = compose(vec![part], options).expect("the document is laid out");
        (composed, directory)
    }

    /// The words on every page, one string per page.
    fn page_texts(composed: &Composed) -> Vec<String> {
        composed
            .layout
            .pages
            .iter()
            .map(|page| {
                page.runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// The number printed at the foot of a page, when it has one.
    fn printed_number(composed: &Composed, page: usize) -> Option<String> {
        let layout_page = composed.layout.pages.get(page)?;
        let foot = composed.frame.height - composed.frame.margin;
        layout_page
            .runs
            .iter()
            .rev()
            .find(|run| run.y > foot && !run.text.is_empty() && run.text.chars().all(|c| c.is_ascii_digit()))
            .map(|run| run.text.clone())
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
    fn a_link_becomes_a_clickable_rectangle_and_the_switch_removes_it() {
        let markdown = "A [site](https://example.com/) and [Google Scholar](https://scholar.example/) \
                        and [E-mail](mailto:a@b.test).\n";
        let (composed, _directory) = laid_out(markdown, &ConvertOptions::default());
        let urls: Vec<&str> = composed
            .layout
            .pages
            .iter()
            .flat_map(|page| page.links.iter())
            .map(|link| link.url.as_str())
            .collect();
        for url in [
            "https://example.com/",
            "https://scholar.example/",
            "mailto:a@b.test",
        ] {
            assert!(urls.contains(&url), "no rectangle for {url}: {urls:?}");
        }

        let (_directory, bytes) = convert_markdown(markdown, &ConvertOptions::default());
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
        let (composed, _directory) = laid_out(markdown, &without_links);
        assert!(
            composed.layout.pages.iter().all(|page| page.links.is_empty()),
            "the switch removes every rectangle"
        );
        let (_directory, bytes) = convert_markdown(markdown, &without_links);
        assert!(
            !String::from_utf8_lossy(&bytes).contains("/URI"),
            "the switch removes the annotation from the PDF"
        );
    }

    #[test]
    fn a_report_opens_on_a_cover_and_a_contents_page() {
        let options = ConvertOptions::for_template(Template::Report);
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        let pages = page_texts(&composed);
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
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        let pages = page_texts(&composed);
        let first_body = pages
            .iter()
            .enumerate()
            .skip(2)
            .find(|(_, page)| page.contains("Introdução"))
            .map(|(index, _)| index)
            .expect("the body page was found");
        let printed = printed_number(&composed, first_body).expect("the body page is numbered");
        let contents = &composed.layout.pages[1];
        let at = contents
            .runs
            .iter()
            .position(|run| run.text == "Introdução")
            .expect("the contents lists the section");
        let number = contents.runs[at..]
            .iter()
            .map(|run| run.text.as_str())
            .find(|text| !text.is_empty() && text.chars().all(|character| character.is_ascii_digit()))
            .expect("the contents prints a page");
        assert_eq!(number, printed, "the contents and the footer name the same page");
    }

    #[test]
    fn the_body_is_numbered_from_one_and_never_in_english() {
        let options = ConvertOptions::for_template(Template::Report);
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        assert_eq!(printed_number(&composed, 2).as_deref(), Some("1"));
        assert_eq!(printed_number(&composed, 3).as_deref(), Some("2"));
        assert_eq!(printed_number(&composed, 0), None, "the cover is not numbered");
        assert_eq!(printed_number(&composed, 1), None, "the contents is not numbered");
        for page in page_texts(&composed) {
            assert!(!page.contains("Page "), "the English counter is gone: {page:?}");
        }
    }

    #[test]
    fn the_report_starts_each_section_on_a_new_page_and_a_reading_document_does_not() {
        let report = ConvertOptions::for_template(Template::Report);
        let (composed, _directory) = laid_out(REPORT_SOURCE, &report);
        let pages = page_texts(&composed);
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
        let (composed, _directory) = laid_out(REPORT_SOURCE, &folio);
        let pages = page_texts(&composed);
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
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        assert_eq!(printed_number(&composed, 0).as_deref(), Some("1"));
    }

    #[test]
    fn a_reading_document_keeps_its_title_block() {
        let options = ConvertOptions::for_template(Template::Folio);
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        let pages = page_texts(&composed);
        assert!(pages[0].contains("Relatório Anual"), "{:?}", pages[0]);
        assert!(
            pages[0].contains("L. Arandas"),
            "the author is in the block: {:?}",
            pages[0]
        );
        assert!(
            pages[0].contains("2026-12-06"),
            "the date is the small line above the title: {:?}",
            pages[0]
        );
        assert!(
            pages[0].contains("Introdução"),
            "the block shares the page with the prose: {:?}",
            pages[0]
        );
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
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).expect("hayro parses it");
        assert_eq!(report.files[0].pages, pdf.pages().len());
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
        let (composed, _directory) = laid_out(REPORT_SOURCE, &options);
        let pages = page_texts(&composed);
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

        let first_part = prepare(&first, &options, true, &mut quiet).expect("the first part");
        let second_part = prepare(&second, &options, false, &mut quiet).expect("the second part");
        let composed = compose(vec![first_part, second_part], &options).expect("one book");
        let pages = page_texts(&composed);
        assert!(pages[0].contains("Primeiro Livro"), "{:?}", pages[0]);
        assert!(
            pages[1].contains("Segundo"),
            "the contents lists both files: {:?}",
            pages[1]
        );
        assert!(
            pages
                .iter()
                .any(|page| page.contains("Segundo") && page.contains('2')),
            "the second document continues the numbering: {pages:?}"
        );
        assert_eq!(report.files[0].pages, composed.layout.pages.len());
    }
}
