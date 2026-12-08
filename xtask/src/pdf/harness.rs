//! The visual harness: rasterise a PDF with `hayro`, and compare two documents page by
//! page.
//!
//! It is behind the `pdf` feature because `hayro` is a rasteriser with a large tree, and
//! `xtask` is built by every gate run. The gate never pays for it:
//!
//! ```text
//! cargo xtask-pdf pdf-render a.pdf out/
//! cargo xtask-pdf pdf-diff before.pdf after.pdf --max-percent 0.5
//! ```

/// Rasterise a document to PNGs, one per page.
pub(crate) fn render(args: &[String]) -> anyhow::Result<()> {
    #[cfg(feature = "pdf")]
    {
        real::render(args)
    }
    #[cfg(not(feature = "pdf"))]
    {
        let _ = args;
        Err(anyhow::anyhow!(
            "the rasteriser is behind a feature: run `cargo xtask-pdf pdf-render ...`"
        ))
    }
}

/// Compare two documents, page by page, and fail above a threshold.
pub(crate) fn diff(args: &[String]) -> anyhow::Result<()> {
    #[cfg(feature = "pdf")]
    {
        real::diff(args)
    }
    #[cfg(not(feature = "pdf"))]
    {
        let _ = args;
        Err(anyhow::anyhow!(
            "the rasteriser is behind a feature: run `cargo xtask-pdf pdf-diff ...`"
        ))
    }
}

#[cfg(feature = "pdf")]
mod real {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use anyhow::{Context, bail};

    /// How much a channel may move before the pixel counts as different.
    const TOLERANCE: u8 = 8;

    /// The scale every page is rendered at, so two documents compare like for like.
    const SCALE: f32 = 1.5;

    /// One rendered page, RGBA.
    struct Page {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    }

    /// Write one PNG per page and report the ink on each.
    pub(super) fn render(args: &[String]) -> anyhow::Result<()> {
        let Some((source, rest)) = args.split_first() else {
            bail!("usage: pdf-render <pdf> [output folder]");
        };
        let folder = rest
            .first()
            .map_or_else(|| PathBuf::from("target/render"), PathBuf::from);
        std::fs::create_dir_all(&folder)?;
        let bytes = std::fs::read(source).with_context(|| format!("could not read {source}"))?;
        let pages = render_pages(&bytes)?;
        let stem = Path::new(source)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("page");
        for (index, page) in pages.iter().enumerate() {
            let path = folder.join(format!("{stem}-{}.png", index + 1));
            write_png(&path, page)?;
            println!(
                "{}: {}x{}, {:.1}% ink",
                path.display(),
                page.width,
                page.height,
                ink(page) * 100.0
            );
        }
        Ok(())
    }

    /// Compare every page and report the worst.
    pub(super) fn diff(args: &[String]) -> anyhow::Result<()> {
        let mut paths = Vec::new();
        let mut max_percent = 0.5_f64;
        let mut rest = args.iter();
        while let Some(argument) = rest.next() {
            if argument == "--max-percent" {
                let Some(value) = rest.next() else {
                    bail!("--max-percent wants a number");
                };
                max_percent = value.parse().context("--max-percent wants a number")?;
            } else {
                paths.push(argument.clone());
            }
        }
        let (Some(before), Some(after)) = (paths.first(), paths.get(1)) else {
            bail!("usage: pdf-diff <before.pdf> <after.pdf> [--max-percent 0.5]");
        };
        let left = render_pages(&std::fs::read(before).with_context(|| format!("could not read {before}"))?)?;
        let right = render_pages(&std::fs::read(after).with_context(|| format!("could not read {after}"))?)?;
        if left.len() != right.len() {
            bail!(
                "the documents do not have the same number of pages: {before} has {}, {after} has {}",
                left.len(),
                right.len()
            );
        }
        let mut worst: f64 = 0.0;
        for (index, (a, b)) in left.iter().zip(&right).enumerate() {
            if (a.width, a.height) != (b.width, b.height) {
                println!(
                    "page {}: {}x{} against {}x{}, counted as entirely different",
                    index + 1,
                    a.width,
                    a.height,
                    b.width,
                    b.height
                );
                worst = 100.0;
                continue;
            }
            let (percent, mean) = compare(a, b);
            println!(
                "page {}: {percent:.2}% differ (mean delta {mean:.2}), {}x{}",
                index + 1,
                a.width,
                a.height
            );
            worst = worst.max(percent);
        }
        if worst > max_percent {
            bail!("{worst:.2}% of the worst page differs, over the {max_percent:.2}% allowed");
        }
        println!("pdf-diff: worst page {worst:.2}% <= {max_percent:.2}%");
        Ok(())
    }

    /// Every page of a document, at the fixed scale.
    fn render_pages(bytes: &[u8]) -> anyhow::Result<Vec<Page>> {
        let pdf = hayro::hayro_syntax::Pdf::new(bytes.to_vec())
            .map_err(|error| anyhow::anyhow!("the PDF could not be parsed: {error:?}"))?;
        let pages = pdf.pages();
        let cache = hayro::RenderCache::new();
        let settings = hayro::RenderSettings::default();
        let interpreter = hayro::hayro_interpret::InterpreterSettings {
            font_resolver: Arc::new(|query| match query {
                hayro::hayro_interpret::font::FontQuery::Standard(font) => Some(font.get_font_data()),
                hayro::hayro_interpret::font::FontQuery::Fallback(fallback) => {
                    Some(fallback.pick_standard_font().get_font_data())
                }
            }),
            ..Default::default()
        };
        let mut rendered = Vec::new();
        let mut index = 0;
        while let Some(page) = pages.get(index) {
            let pixmap_settings = hayro::PixmapSettings {
                x_scale: SCALE,
                y_scale: SCALE,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            };
            let pixmap = hayro::render(page, &cache, &interpreter, &settings, &pixmap_settings);
            rendered.push(Page {
                width: u32::from(pixmap.width()),
                height: u32::from(pixmap.height()),
                rgba: pixmap.data_as_u8_slice().to_vec(),
            });
            index += 1;
        }
        if rendered.is_empty() {
            bail!("the document has no page");
        }
        Ok(rendered)
    }

    /// The percentage of pixels that moved, and the mean channel delta of the whole page.
    fn compare(a: &Page, b: &Page) -> (f64, f64) {
        let mut different = 0_u64;
        let mut total = 0_u64;
        let mut sum = 0_f64;
        for (left, right) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
            let delta: u32 = left
                .iter()
                .zip(right)
                .map(|(l, r)| u32::from(l.abs_diff(*r)))
                .sum();
            sum += f64::from(delta) / 4.0;
            if delta > u32::from(TOLERANCE) * 3 {
                different += 1;
            }
            total += 1;
        }
        if total == 0 {
            return (0.0, 0.0);
        }
        (different as f64 * 100.0 / total as f64, sum / total as f64)
    }

    /// The fraction of pixels that are not near-white.
    fn ink(page: &Page) -> f64 {
        let mut marked = 0_u64;
        let mut total = 0_u64;
        for pixel in page.rgba.chunks_exact(4) {
            if pixel.iter().take(3).any(|channel| *channel < 240) {
                marked += 1;
            }
            total += 1;
        }
        if total == 0 {
            0.0
        } else {
            marked as f64 / total as f64
        }
    }

    /// Write one page as an 8-bit RGBA PNG.
    fn write_png(path: &Path, page: &Page) -> anyhow::Result<()> {
        let file =
            std::fs::File::create(path).with_context(|| format!("could not create {}", path.display()))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), page.width, page.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&page.rgba)?;
        Ok(())
    }
}
