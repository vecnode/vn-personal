//! Markdown to PDF, in process.
//!
//! The converter is `pulldown-cmark` for the Markdown and `printpdf` for the page: the
//! prose becomes HTML, the HTML is paginated by `printpdf`'s own layout engine, and the PDF
//! is written beside the Desktop. No pandoc, no TeX, no container.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, bail};
use printpdf::{Base64OrRaw, GeneratePdfOptions, PdfDocument, PdfSaveOptions, PdfWarnMsg};
use pulldown_cmark::{Options, Parser, html};
use vn_core::output::LogEntry;
use vnp_core::docproc::{ConvertOptions, ConvertReport, ConvertedFile, Paper};

use crate::paths::Paths;
use crate::store;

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

/// Convert every Markdown file under `input` to PDF.
///
/// `input` is a file or a folder. A folder is walked recursively; the PDFs keep the
/// folder's relative structure under a timestamped folder on the Desktop.
///
/// # Errors
///
/// The input does not exist, nothing under it is Markdown, a file cannot be read, or the
/// PDF engine refuses a document.
pub fn convert(
    _paths: &Paths,
    input: &str,
    output_root: &Path,
    options: &ConvertOptions,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<ConvertReport> {
    let root = std::fs::canonicalize(input).with_context(|| format!("could not find {input}"))?;
    let sources = collect_markdown(&root)?;
    if sources.is_empty() {
        bail!("no .md or .markdown file was found under {}", root.display());
    }
    let stamp = folder_stamp();
    let folder = output_root.join(format!("pdf-{stamp}"));
    std::fs::create_dir_all(&folder).with_context(|| format!("could not create {}", folder.display()))?;

    let base = if root.is_dir() {
        root.clone()
    } else {
        root.parent().unwrap_or(&root).to_path_buf()
    };
    let fonts = font_map();
    let mut files = Vec::new();
    let mut warnings = 0_usize;
    for source in sources {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let relative = source.strip_prefix(&base).unwrap_or(&source);
        let output = folder.join(relative).with_extension("pdf");
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        let count = convert_one(&source, &output, options, &fonts, report)?;
        warnings += count;
        files.push(ConvertedFile {
            source: source.display().to_string(),
            output: output.display().to_string(),
        });
        report(LogEntry::Info(format!(
            "[DOC] {} → {}",
            relative.display(),
            output.display()
        )));
    }
    Ok(ConvertReport {
        folder: folder.display().to_string(),
        files,
        warnings,
    })
}

/// Convert one Markdown file and return how many PDF warnings it produced.
fn convert_one(
    source: &Path,
    output: &Path,
    options: &ConvertOptions,
    fonts: &BTreeMap<String, Base64OrRaw>,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<usize> {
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
    let (title, body) = split_frontmatter(text);
    let (body, images) = collect_images(body, source, report)?;
    let html = render_html(body, options, title.as_deref(), &images.dimensions);
    let page = page_options(options);

    let mut warnings: Vec<PdfWarnMsg> = Vec::new();
    let document = PdfDocument::from_html(&html, &images.bytes, fonts, &page, &mut warnings)
        .map_err(|error| anyhow::anyhow!("the PDF engine refused {}: {error}", source.display()))?;
    let mut save_warnings: Vec<PdfWarnMsg> = Vec::new();
    let bytes = document.save(&PdfSaveOptions::default(), &mut save_warnings);
    if bytes.len() < 32 || !bytes.starts_with(b"%PDF") {
        bail!("the PDF engine produced no PDF for {}", source.display());
    }
    write_atomic(output, &bytes)?;
    Ok(warnings.len() + save_warnings.len())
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

/// The fonts the HTML names, with the faces this application ships.
fn font_map() -> BTreeMap<String, Base64OrRaw> {
    let mut fonts = BTreeMap::new();
    fonts.insert("Inter".to_owned(), Base64OrRaw::Raw(INTER.to_vec()));
    fonts.insert(
        "Inter SemiBold".to_owned(),
        Base64OrRaw::Raw(INTER_SEMIBOLD.to_vec()),
    );
    fonts.insert("JetBrains Mono".to_owned(), Base64OrRaw::Raw(JETBRAINS.to_vec()));
    fonts
}

/// Split a leading YAML front matter block from the Markdown body.
fn split_frontmatter(text: &str) -> (Option<String>, &str) {
    let Some(rest) = text.strip_prefix("---") else {
        return (None, text);
    };
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n'));
    let Some(rest) = rest else {
        return (None, text);
    };
    let Some(end) = rest.find("\n---") else {
        return (None, text);
    };
    let front = &rest[..end];
    let body = &rest[end + 4..];
    let body = body
        .strip_prefix("\r\n")
        .or_else(|| body.strip_prefix('\n'))
        .unwrap_or(body);
    let title = front
        .lines()
        .find_map(|line| line.strip_prefix("title:"))
        .map(|value| value.trim().trim_matches('"').trim_matches('\'').to_owned())
        .filter(|value| !value.is_empty());
    (title, body)
}

/// Read every local image a document names, keyed by the name the HTML uses.
/// The images a document names: the bytes to embed and the size to draw them at.
struct CollectedImages {
    bytes: BTreeMap<String, Base64OrRaw>,
    dimensions: BTreeMap<String, (u32, u32)>,
}

fn collect_images<'a>(
    markdown: &'a str,
    source: &Path,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<(&'a str, CollectedImages)> {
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

fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options
}

/// The HTML the page is laid out from.
fn render_html(
    markdown: &str,
    options: &ConvertOptions,
    title: Option<&str>,
    dimensions: &BTreeMap<String, (u32, u32)>,
) -> String {
    let parser = Parser::new_ext(markdown, markdown_options());
    let mut body = String::new();
    html::push_html(&mut body, parser);
    for (destination, (width, height)) in dimensions {
        let from = format!("src=\"{destination}\"");
        let to = format!("src=\"{destination}\" style=\"width:{width}px;height:{height}px\"");
        body = body.replace(&from, &to);
    }
    let title = title.map(|title| format!("<h1 class=\"doc-title\">{}</h1>", escape_html(title)));
    let title = title.unwrap_or_default();
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><style>\
         body{{font-family:\"Inter\";font-size:{size}pt;line-height:1.45;color:#1f1f1a;margin:0;}}\
         h1,h2,h3,h4,h5,h6{{font-family:\"Inter SemiBold\";color:#1f1f1a;line-height:1.2;}}\
         strong,b{{font-family:\"Inter SemiBold\";font-weight:normal;}}\
         em,i{{font-style:italic;}}\
         h1{{font-size:1.8em;}} h2{{font-size:1.45em;}} h3{{font-size:1.2em;}}\
         .doc-title{{font-size:2.0em;margin-top:0;}}\
         code,pre{{font-family:\"JetBrains Mono\";font-size:0.85em;}}\
         pre{{background:#f3f1e9;padding:8pt;border-radius:4pt;white-space:pre-wrap;}}\
         code{{background:#f3f1e9;padding:0 3pt;border-radius:3pt;}}\
         blockquote{{border-left:3pt solid #cdcabf;margin-left:0;padding-left:10pt;color:#66655f;}}\
         table{{border-collapse:collapse;width:100%;}}\
         th,td{{border:0.5pt solid #dfddd5;padding:4pt;text-align:left;}}\
         th{{font-family:\"Inter SemiBold\";background:#fbfaf7;}}\
         img{{max-width:100%;}}\
         a{{color:{link};text-decoration:none;}}\
         hr{{border:none;border-top:0.5pt solid #dfddd5;}}\
         </style></head><body>{title}{body}</body></html>",
        size = options.font_size,
        link = options.link_colour.css()
    )
}

/// The page setup the layout engine uses.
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
        show_page_numbers: Some(true),
        skip_first_page: Some(true),
        ..GeneratePdfOptions::default()
    }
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

fn escape_html(text: &str) -> String {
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

/// The paper size a label maps to, for the command line.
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
    fn a_front_matter_title_is_split_from_the_body() {
        let (title, body) = split_frontmatter("---\ntitle: A Note\n---\n\nHello");
        assert_eq!(title.as_deref(), Some("A Note"));
        assert_eq!(body.trim(), "Hello");
    }

    #[test]
    fn a_document_without_front_matter_is_unchanged() {
        let (title, body) = split_frontmatter("# Hello\n");
        assert_eq!(title, None);
        assert_eq!(body, "# Hello\n");
    }

    #[test]
    fn headings_become_html() {
        let html = render_html(
            "# Title\n\nText **bold**",
            &ConvertOptions::default(),
            None,
            &BTreeMap::new(),
        );
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
    }

    #[test]
    fn an_image_gets_an_explicit_size() {
        let mut dimensions = BTreeMap::new();
        dimensions.insert("mark.png".to_owned(), (100, 50));
        let html = render_html(
            "![the mark](mark.png)",
            &ConvertOptions::default(),
            None,
            &dimensions,
        );
        assert!(html.contains("style=\"width:100px;height:50px\""));
    }

    #[test]
    fn a_title_is_escaped() {
        let html = render_html(
            "body",
            &ConvertOptions::default(),
            Some("<A & B>"),
            &BTreeMap::new(),
        );
        assert!(html.contains("&lt;A &amp; B&gt;"));
    }

    #[test]
    fn only_markdown_files_are_collected() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        let directory = tempfile::Builder::new()
            .prefix("vn-personal-docproc-")
            .tempdir_in(&root)
            .expect("a temporary directory");
        std::fs::write(directory.path().join("a.md"), "# A").expect("a");
        std::fs::write(directory.path().join("b.txt"), "b").expect("b");
        std::fs::create_dir_all(directory.path().join("sub")).expect("sub");
        std::fs::write(directory.path().join("sub").join("c.markdown"), "# C").expect("c");
        let found = collect_markdown(directory.path()).expect("the walk");
        assert_eq!(found.len(), 2);
    }
}
