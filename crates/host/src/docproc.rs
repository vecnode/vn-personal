//! Markdown to PDF, in process.
//!
//! The converter is `pulldown-cmark` for the Markdown and `printpdf` for the page: the
//! prose becomes HTML, the HTML is paginated by `printpdf`'s own layout engine, and the PDF
//! is written in `output/` beside the executable. No pandoc, no TeX, no container.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, bail};
use printpdf::{
    Actions, Base64OrRaw, GeneratePdfOptions, LinkAnnotation, Op, PdfDocument, PdfSaveOptions, PdfWarnMsg,
    Pt, Rect,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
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
/// folder's relative structure under a timestamped folder in the output root, which is
/// `output/` beside the executable unless the person named another one.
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
    std::fs::create_dir_all(&folder)
        .map_err(|error| anyhow::anyhow!("could not create {}: {error}", folder.display()))?;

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
                .map_err(|error| anyhow::anyhow!("could not create {}: {error}", parent.display()))?;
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
    let mut document = PdfDocument::from_html(&html, &images.bytes, fonts, &page, &mut warnings)
        .map_err(|error| anyhow::anyhow!("the PDF engine refused {}: {error}", source.display()))?;
    if options.clickable_links {
        add_links(&mut document, &collect_links(body));
    }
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
        show_page_numbers: Some(options.page_numbers),
        skip_first_page: Some(true),
        ..GeneratePdfOptions::default()
    }
}

/// The links the Markdown names, as (label, address).
///
/// The label is the words a reader sees; only an absolute address (`http`, `https`,
/// `mailto`) can become a PDF link, because a relative one has no page to open.
fn collect_links(markdown: &str) -> Vec<(String, String)> {
    let mut links = Vec::new();
    let mut current: Option<(String, String)> = None;
    for event in Parser::new_ext(markdown, markdown_options()) {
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
    fn the_output_folder_is_created_and_then_must_take_a_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        let directory = tempfile::Builder::new()
            .prefix("vn-personal-output-")
            .tempdir_in(&root)
            .expect("a temporary directory");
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
        // The workspace's own `target/tmp`, not the system temp: a sandboxed test process
        // on Windows may be refused the latter, and a test that cannot create a folder says
        // nothing about the rule it is checking.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        let directory = tempfile::Builder::new()
            .prefix("vn-personal-docproc-")
            .tempdir_in(&root)
            .expect("a temporary directory");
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
    fn the_page_number_switch_reaches_the_layout_engine() {
        let on = ConvertOptions::default();
        assert_eq!(page_options(&on).show_page_numbers, Some(true));
        let off = ConvertOptions {
            page_numbers: false,
            ..ConvertOptions::default()
        };
        assert_eq!(page_options(&off).show_page_numbers, Some(false));
    }

    #[test]
    fn a_link_becomes_a_clickable_rectangle_and_the_switch_removes_it() {
        use std::sync::atomic::AtomicBool;

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        let directory = tempfile::Builder::new()
            .prefix("vn-personal-links-")
            .tempdir_in(&root)
            .expect("a temporary directory");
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
            &source.display().to_string(),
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
            &source.display().to_string(),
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
