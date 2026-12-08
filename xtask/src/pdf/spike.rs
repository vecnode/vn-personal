//! The Phase 0 document: two pages, three faces, an image, a link and two bookmarks.
//!
//! It exists to prove the writer against a real reader before any of the layout engine
//! exists. When Phase 4 moves this module into `vnp-host`, the canvas stays — it is what a
//! laid-out page turns into.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::font::{self, Face};
use super::{Bookmark, Pdf, Rect, Used, number, resource_name, text};

/// A4, in points.
const PAGE: (f32, f32) = (595.28, 841.89);

/// The frame every template shares.
const MARGIN: f32 = 72.0;

/// Ink, muted and accent, the same three the window draws with.
const INK: [f32; 3] = [0.09, 0.11, 0.10];
const MUTED: [f32; 3] = [0.35, 0.40, 0.38];
const ACCENT: [f32; 3] = [0.18, 0.44, 0.37];
const CODE: [f32; 3] = [0.95, 0.96, 0.95];

/// The ops of one page, and the glyphs it used.
struct Canvas {
    ops: String,
    used: Used,
}

impl Canvas {
    fn new() -> Self {
        Self {
            ops: String::new(),
            used: BTreeMap::new(),
        }
    }

    fn fill(&mut self, rect: Rect, colour: [f32; 3]) {
        self.ops.push_str(&format!(
            "{} {} {} rg\n{} {} {} {} re f\n",
            number(colour[0]),
            number(colour[1]),
            number(colour[2]),
            number(rect.x),
            number(rect.y),
            number(rect.width),
            number(rect.height),
        ));
    }

    fn rule(&mut self, from: f32, to: f32, y: f32, width: f32, colour: [f32; 3]) {
        self.ops.push_str(&format!(
            "{} {} {} RG\n{} w\n{} {} m {} {} l S\n",
            number(colour[0]),
            number(colour[1]),
            number(colour[2]),
            number(width),
            number(from),
            number(y),
            number(to),
            number(y),
        ));
    }

    fn image(&mut self, resource: &str, rect: Rect) {
        self.ops.push_str(&format!(
            "q\n{} 0 0 {} {} {} cm\n/{} Do\nQ\n",
            number(rect.width),
            number(rect.height),
            number(rect.x),
            number(rect.y),
            resource,
        ));
    }

    /// Draw a string at a baseline and return its width.
    fn text(
        &mut self,
        face: &Face,
        resource: &str,
        size: f32,
        x: f32,
        y: f32,
        colour: [f32; 3],
        value: &str,
    ) -> f32 {
        let glyphs = face.glyphs(value);
        if glyphs.is_empty() {
            return 0.0;
        }
        {
            let slot = self.used.entry(face.name).or_default();
            for (glyph, character) in glyphs.iter().zip(value.chars()) {
                slot.entry(*glyph).or_insert(character);
            }
        }
        let mut hex = String::with_capacity(glyphs.len() * 4);
        for glyph in &glyphs {
            hex.push_str(&format!("{glyph:04X}"));
        }
        self.ops.push_str(&format!(
            "BT\n/{resource} {} Tf\n{} {} {} rg\n1 0 0 1 {} {} Tm\n<{hex}> Tj\nET\n",
            number(size),
            number(colour[0]),
            number(colour[1]),
            number(colour[2]),
            number(x),
            number(y),
        ));
        face.measure(value, size)
    }
}

/// Write the spike to `target/spike/spike.pdf` and say what it is.
///
/// `--shift <points>` moves the first page up by that many points and writes
/// `spike-shift.pdf` instead. It is there so `pdf-diff` has something to measure: a harness
/// that has never reported a difference has not been proved to see one.
pub(crate) fn run(args: &[String]) -> anyhow::Result<()> {
    let mut shift = 0.0_f32;
    let mut rest = args.iter();
    while let Some(argument) = rest.next() {
        if argument == "--shift" {
            shift = rest.next().and_then(|value| value.parse().ok()).unwrap_or(0.0);
        }
    }
    let faces = Face::bundled()?;
    let regular = faces.first().ok_or_else(|| anyhow::anyhow!("no regular face"))?;
    let semibold = faces.get(1).ok_or_else(|| anyhow::anyhow!("no semibold face"))?;
    let mono = faces.get(2).ok_or_else(|| anyhow::anyhow!("no mono face"))?;

    let mut first = Canvas::new();
    let mut second = Canvas::new();

    // Page one: a title block, three lines of prose, a link and an image.
    let (width, height) = PAGE;
    let right = width - MARGIN;
    first.rule(MARGIN, right, 770.0, 2.0, ACCENT);
    first.text(semibold, "InterSemiBold", 30.0, MARGIN, 720.0, INK, "vn-personal");
    first.text(
        regular,
        "InterRegular",
        13.0,
        MARGIN,
        694.0,
        MUTED,
        "Conversão de Markdown para PDF",
    );
    let lines = [
        "Um conversor de Markdown para PDF, sem contentor, sem TeX e sem rede.",
        "O documento é composto nesta máquina, a partir das mesmas três famílias",
        "que a janela desenha, com um mapa ToUnicode para cada glifo usado.",
    ];
    let mut y = 646.0;
    for line in lines {
        first.text(regular, "InterRegular", 10.5, MARGIN, y, INK, line);
        y -= 15.0;
    }
    let link = "github.com/vecnode/vn-personal";
    let link_width = first.text(regular, "InterRegular", 10.5, MARGIN, 566.0, ACCENT, link);
    let link_rect = Rect {
        x: MARGIN - 1.0,
        y: 562.0,
        width: link_width + 2.0,
        height: 13.0,
    };
    first.rule(link_rect.x, link_rect.x + link_rect.width, 562.0, 0.5, ACCENT);
    first.image(
        "Mark",
        Rect {
            x: MARGIN,
            y: 470.0,
            width: 240.0,
            height: 64.0,
        },
    );
    first.text(
        regular,
        "InterRegular",
        8.5,
        MARGIN,
        456.0,
        MUTED,
        "Figure 1 — a synthesised gradient, embedded as a DeviceRGB XObject.",
    );
    first.text(regular, "InterRegular", 9.0, MARGIN, 60.0, MUTED, "1");

    // Page two: a heading, a code block and accented prose.
    second.text(semibold, "InterSemiBold", 16.0, MARGIN, 760.0, INK, "Código");
    second.fill(
        Rect {
            x: MARGIN,
            y: 690.0,
            width: right - MARGIN,
            height: 58.0,
        },
        CODE,
    );
    let code = [
        "let bytes = document.save(catalog, Some(info));",
        "assert!(bytes.starts_with(b\"%PDF\"));",
        "// the header, the objects, then the xref table",
    ];
    let mut code_y = 728.0;
    for line in code {
        second.text(mono, "JetBrainsMonoRegular", 9.0, MARGIN + 8.0, code_y, INK, line);
        code_y -= 13.0;
    }
    second.text(
        regular,
        "InterRegular",
        10.5,
        MARGIN,
        654.0,
        INK,
        "ação, coração, ã, ç, é, ü — o mapa ToUnicode cobre cada um deles.",
    );
    second.text(regular, "InterRegular", 9.0, MARGIN, 60.0, MUTED, "2");

    // One used-glyph table for the whole document, because a font is embedded once.
    let mut used: Used = BTreeMap::new();
    for canvas in [&first, &second] {
        for (name, glyphs) in &canvas.used {
            let slot = used.entry(name).or_default();
            for (glyph, character) in glyphs {
                slot.insert(*glyph, *character);
            }
        }
    }

    let mut pdf = Pdf::new();
    let regular_id = font::embed(
        &mut pdf,
        regular,
        used.get(regular.name).map_or(&EMPTY, |map| map),
    );
    let semibold_id = font::embed(
        &mut pdf,
        semibold,
        used.get(semibold.name).map_or(&EMPTY, |map| map),
    );
    let mono_id = font::embed(&mut pdf, mono, used.get(mono.name).map_or(&EMPTY, |map| map));

    let mark = image(&mut pdf, 240, 64);

    if shift != 0.0 {
        first.ops = format!("q\n1 0 0 1 0 {} cm\n{}Q\n", number(shift), first.ops.as_str());
    }
    let first_content = pdf.add(
        format!("<< /Length {} >>", first.ops.len()),
        Some(first.ops.clone().into_bytes()),
    );
    let second_content = pdf.add(
        format!("<< /Length {} >>", second.ops.len()),
        Some(second.ops.clone().into_bytes()),
    );

    let pages = pdf.reserve();
    let link_annotation = pdf.add(
        format!(
            "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] \
             /A << /S /URI /URI {} >> >>",
            number(link_rect.x),
            number(link_rect.y),
            number(link_rect.x + link_rect.width),
            number(link_rect.y + link_rect.height),
            text("https://github.com/vecnode/vn-personal"),
        ),
        None,
    );

    let resources = format!(
        "/Font << /{} {regular_id} 0 R /{} {semibold_id} 0 R /{} {mono_id} 0 R >> \
         /XObject << /Mark {mark} 0 R >>",
        resource_name(regular.name),
        resource_name(semibold.name),
        resource_name(mono.name),
    );
    let media = format!("[0 0 {} {}]", number(width), number(height));
    let page_one = pdf.add(
        format!(
            "<< /Type /Page /Parent {pages} 0 R /MediaBox {media} /Resources << {resources} >> \
             /Contents {first_content} 0 R /Annots [{link_annotation} 0 R] >>"
        ),
        None,
    );
    let page_two = pdf.add(
        format!(
            "<< /Type /Page /Parent {pages} 0 R /MediaBox {media} /Resources << {resources} >> \
             /Contents {second_content} 0 R >>"
        ),
        None,
    );
    pdf.put(
        pages,
        format!("<< /Type /Pages /Kids [{page_one} 0 R {page_two} 0 R] /Count 2 >>"),
        None,
    );

    let bookmarks = [
        Bookmark {
            title: "vn-personal".to_owned(),
            page: page_one,
            top: 780.0,
        },
        Bookmark {
            title: "Código".to_owned(),
            page: page_two,
            top: 780.0,
        },
    ];
    let outline = outline(&mut pdf, &bookmarks);

    let info = pdf.add(
        format!(
            "<< /Title {} /Author {} /Creator (vn-personal) /Producer (vn-personal) >>",
            text("vn-personal — the engine spike"),
            text("vecnode"),
        ),
        None,
    );
    let catalog = pdf.add(
        format!("<< /Type /Catalog /Pages {pages} 0 R /Outlines {outline} 0 R >>"),
        None,
    );
    let bytes = pdf.save(catalog, Some(info));

    let folder = PathBuf::from("target").join("spike");
    std::fs::create_dir_all(&folder)?;
    let name = if shift == 0.0 {
        "spike.pdf"
    } else {
        "spike-shift.pdf"
    };
    let path = folder.join(name);
    std::fs::write(&path, &bytes)?;
    println!(
        "pdf-spike: {} ({} bytes, 2 pages, 3 faces, 1 image, 1 link, 2 bookmarks)",
        path.display(),
        bytes.len()
    );
    Ok(())
}

/// An empty glyph table, for a face that drew nothing.
static EMPTY: BTreeMap<u16, char> = BTreeMap::new();

/// The `Outlines` tree, flat: one item per bookmark, in order.
fn outline(pdf: &mut Pdf, bookmarks: &[Bookmark]) -> u32 {
    let root = pdf.reserve();
    let mut ids = Vec::with_capacity(bookmarks.len());
    for bookmark in bookmarks {
        let id = pdf.reserve();
        ids.push((id, bookmark));
    }
    for (position, (id, bookmark)) in ids.iter().enumerate() {
        let next = ids
            .get(position + 1)
            .map_or_else(String::new, |(id, _)| format!(" /Next {id} 0 R"));
        let previous = position
            .checked_sub(1)
            .and_then(|index| ids.get(index))
            .map_or_else(String::new, |(id, _)| format!(" /Prev {id} 0 R"));
        pdf.put(
            *id,
            format!(
                "<< /Title {} /Parent {root} 0 R /Dest [{} 0 R /XYZ 0 {} null]{previous}{next} >>",
                text(&bookmark.title),
                bookmark.page,
                number(bookmark.top),
            ),
            None,
        );
    }
    let first = ids.first().map_or(0, |(id, _)| *id);
    let last = ids.last().map_or(0, |(id, _)| *id);
    pdf.put(
        root,
        format!(
            "<< /Type /Outlines /First {first} 0 R /Last {last} 0 R /Count {} >>",
            ids.len()
        ),
        None,
    );
    root
}

/// A DeviceRGB image: a verdigris gradient with one lighter band, so a reader that drops
/// the XObject is obvious in the diff.
fn image(pdf: &mut Pdf, width: u32, height: u32) -> u32 {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let t = x as f32 / width as f32;
            let band = if (20..44).contains(&y) { 1.18 } else { 1.0 };
            let mix = |from: f32, to: f32| ((from + (to - from) * t) * band).clamp(0.0, 1.0);
            let red = mix(0.184, 0.094);
            let green = mix(0.435, 0.227);
            let blue = mix(0.369, 0.192);
            pixels.push((red * 255.0) as u8);
            pixels.push((green * 255.0) as u8);
            pixels.push((blue * 255.0) as u8);
        }
    }
    pdf.add(
        format!(
            "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>",
            pixels.len()
        ),
        Some(pixels),
    )
}
