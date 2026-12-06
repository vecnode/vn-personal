//! Reading a PDF from `library/`: its text through `vn-pdf`, its pixels through `hayro`.
//!
//! The text reader is the suite's (`vn-pdf`): bounded, pure Rust, and honest about what it
//! could not read. The rasteriser is `hayro`, also pure Rust and CPU-only. Neither one is
//! given a path by a page: this module resolves the relative name against `library/` and
//! refuses anything that leaves it.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use vnp_core::state::{ReaderDocument, ReaderPage, RenderedPage};

use crate::paths::Paths;

/// The largest file the reader will look at. A PDF is attacker-controlled input; the text
/// reader has its own budget, and this one stops the read before it allocates.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The widest page image the renderer will produce.
const MAX_RENDER_WIDTH: f32 = 2_400.0;

/// The tallest page image the renderer will produce.
const MAX_RENDER_HEIGHT: f32 = 3_600.0;

/// Resolve a name relative to `library/`, refusing anything that leaves it.
fn resolve_pdf(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    if rel.trim().is_empty() {
        bail!("no document was named");
    }
    let relative = Path::new(rel);
    if relative.is_absolute() {
        bail!("the document name must be relative to library/");
    }
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        bail!("the document name may not contain `.`, `..` or a root");
    }
    if !relative
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    {
        bail!("only PDF files can be opened in the reader");
    }
    let root = std::fs::canonicalize(root).context("could not resolve library/")?;
    let full = std::fs::canonicalize(root.join(relative))
        .with_context(|| format!("could not find {rel} in library/"))?;
    if full != root && !full.starts_with(&root) {
        bail!("the document is outside library/");
    }
    Ok(full)
}

/// Read a PDF's text and page sizes.
///
/// # Errors
///
/// No library was found, the name leaves `library/`, the file is too large, or `vn-pdf`
/// refuses the bytes.
pub fn open(paths: &Paths, rel: &str) -> anyhow::Result<ReaderDocument> {
    let root = paths
        .library_dir
        .as_ref()
        .context("no library/ folder was found")?;
    let full = resolve_pdf(root, rel)?;
    let size = std::fs::metadata(&full)
        .with_context(|| format!("could not read {}", full.display()))?
        .len();
    if size > MAX_BYTES {
        bail!(
            "the PDF is larger than the {} MiB the reader allows",
            MAX_BYTES / 1024 / 1024
        );
    }
    let bytes = std::fs::read(&full).with_context(|| format!("could not read {}", full.display()))?;
    let document = vn_pdf::load(&bytes, &vn_pdf::Limits::default())
        .map_err(|error| anyhow::anyhow!("the PDF could not be read: {error}"))?;
    if document.pages.is_empty() {
        bail!("the PDF has no readable pages");
    }
    let title = document
        .metadata
        .title
        .clone()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| {
            Path::new(rel)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(rel)
                .to_owned()
        });
    let pages = document
        .pages
        .iter()
        .map(|page| ReaderPage {
            number: page.number,
            width: page.width,
            height: page.height,
            text: page.text.clone(),
        })
        .collect();
    let problems = document.problems.iter().map(ToString::to_string).collect();
    Ok(ReaderDocument {
        rel: rel.to_owned(),
        title,
        pages,
        problems,
    })
}

/// Render one page to RGBA pixels.
///
/// `width` is the requested image width in pixels; the result is clamped so a page cannot
/// become a multi-gigabyte allocation.
///
/// # Errors
///
/// The name leaves `library/`, the page does not exist, or `hayro` could not draw it.
pub fn render(paths: &Paths, rel: &str, page: usize, width: u32) -> anyhow::Result<RenderedPage> {
    let root = paths
        .library_dir
        .as_ref()
        .context("no library/ folder was found")?;
    let full = resolve_pdf(root, rel)?;
    let bytes = std::fs::read(&full).with_context(|| format!("could not read {}", full.display()))?;
    render_bytes(&bytes, page, width)
}

/// Render one page of bytes already in memory.
fn render_bytes(bytes: &[u8], page: usize, width: u32) -> anyhow::Result<RenderedPage> {
    let pdf = hayro::hayro_syntax::Pdf::new(bytes.to_vec())
        .map_err(|error| anyhow::anyhow!("the PDF could not be parsed: {error:?}"))?;
    let pages = pdf.pages();
    let Some(page_ref) = pages.get(page) else {
        bail!("the PDF has no page {}", page + 1);
    };
    let (page_width, page_height) = page_ref.render_dimensions();
    let page_width = page_width.max(1.0);
    let page_height = page_height.max(1.0);
    let requested = width.max(200) as f32;
    let scale = (requested / page_width)
        .min(MAX_RENDER_WIDTH / page_width)
        .min(MAX_RENDER_HEIGHT / page_height)
        .clamp(0.1, 4.0);

    let cache = hayro::RenderCache::new();
    let settings = hayro::RenderSettings::default();
    let pixmap_settings = hayro::PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: hayro::vello_cpu::color::palette::css::WHITE,
    };
    let interpreter = hayro::hayro_interpret::InterpreterSettings {
        font_resolver: Arc::new(|query| match query {
            hayro::hayro_interpret::font::FontQuery::Standard(font) => Some(font.get_font_data()),
            hayro::hayro_interpret::font::FontQuery::Fallback(fallback) => {
                Some(fallback.pick_standard_font().get_font_data())
            }
        }),
        ..Default::default()
    };
    let pixmap = hayro::render(page_ref, &cache, &interpreter, &settings, &pixmap_settings);
    let width = u32::from(pixmap.width());
    let height = u32::from(pixmap.height());
    Ok(RenderedPage {
        number: u32::try_from(page + 1).unwrap_or(u32::MAX),
        width,
        height,
        rgba: pixmap.data_as_u8_slice().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_library() -> tempfile::TempDir {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        tempfile::Builder::new()
            .prefix("vn-personal-reader-")
            .tempdir_in(&root)
            .expect("a temporary directory")
    }

    #[test]
    fn a_relative_pdf_inside_the_library_resolves() {
        let library = a_library();
        let file = library.path().join("2026-Smith-Notes.pdf");
        std::fs::write(&file, b"%PDF-1.7\n").expect("the fixture");
        let resolved = resolve_pdf(library.path(), "2026-Smith-Notes.pdf").expect("a PDF");
        assert_eq!(resolved, std::fs::canonicalize(file).expect("canonical"));
    }

    #[test]
    fn a_name_that_leaves_the_library_is_refused() {
        let library = a_library();
        assert!(resolve_pdf(library.path(), "../secret.pdf").is_err());
        assert!(resolve_pdf(library.path(), "C:\\secret.pdf").is_err());
        assert!(resolve_pdf(library.path(), "/etc/passwd").is_err());
        assert!(resolve_pdf(library.path(), "..\\secret.pdf").is_err());
    }

    #[test]
    fn a_non_pdf_is_refused_before_it_is_read() {
        let library = a_library();
        std::fs::write(library.path().join("notes.txt"), b"not a pdf").expect("the fixture");
        assert!(resolve_pdf(library.path(), "notes.txt").is_err());
    }
}
