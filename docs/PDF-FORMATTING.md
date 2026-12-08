# PDF formatting

**Status: implemented in 0.1.7.** The alignment, the three gaps and the preview drawn from the
engine's own layout all ship. The design is
[`mockups/processar-format.html`](mockups/processar-format.html) with two stills
([`processar-format.png`](mockups/processar-format.png),
[`processar-format-centro.png`](mockups/processar-format-centro.png)); the controls still to
come are [`mockups/processar-propostas.html`](mockups/processar-propostas.html). This file
records what was built and specifies the rest.

## What the page gained

Five controls, in the **Modelo** card, under *Margem · Corpo · Entrelinha* — the same row shape,
the same `chip` language the *Papel* and *Ligações* rows already use, and a fixed label column
so seven rows start their tracks at one x.

| Control | Shape | Default | Range |
|---|---|---|---|
| **Alinhamento** | four chips, a radio group | Esquerda (Fólio: justificado) | Esquerda · Justificado · Centro · Direita |
| **Entre pontos** | a slider | 3 pt | 0–12 pt |
| **Entre parágrafos** | a slider | 6 / 5 pt | 0–16 pt |
| **Antes de títulos** | a slider | 18 / 15 pt | 0–36 pt |

The alignment applies to **prose and list items**. Headings, the title block and the cover stay
left: a centred heading is a different design decision, and the templates do not ask for one.

> The request said the default today is centre. It was not: `Flow.justified` was a boolean, so
> the body was **justified** on Fólio and **left** on Relatório, and there was no centre
> anywhere in the layout. The four chips added centre and right, and made the justified setting
> a choice rather than a template constant — which is what proposal 08 was for.

## Why «entre pontos» is its own control

`Scale` has a `leading` (baseline to baseline) and a `paragraph` (space after a paragraph), and
the list had neither: the gap between items was the literal `3.0` in
`crates/core/src/docproc/layout/blocks.rs`:

```rust
self.blocks(&item.blocks, indent + marker_indent);
if (self.y - before).abs() < 0.01 {
    self.y += self.scale.leading;   // an item with no text still takes a line
} else {
    self.y += self.scale.item_gap;  // was `3.0`; now the option, which is this control
}
```

The three numbers are not the same thing and a person changing one expects the other two to stay
put:

- **entrelinha** — the distance between two lines *inside* one item;
- **entre pontos** — the distance between one item and the next;
- **entre parágrafos** — the distance after a paragraph, and after the whole list.

The control edits `item_gap` and nothing else. The `self.scale.paragraph * 0.5` after the list
is a fourth number and stays where it is.

## The engine changes

Pure, in `vnp-core`. The seam that turns options into a `Frame`, a `Scale` and a `Palette` is
three methods on `ConvertOptions` — `layout_frame`, `layout_scale` and `layout_palette` — which
the host and the window both call, so a preview and a PDF cannot disagree about what a slider
means.

### A new type, not the table `Align`

`model::Align` is a *column's* alignment and has three states. The document needs four, and the
name should say which one it is:

```rust
/// How the body is set on the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    /// Ragged right, flush left. The default, and what the engine draws today.
    #[default]
    Left,
    /// Every line centred in the measure, last line included.
    Center,
    /// Ragged left, flush right.
    Right,
    /// Flush both edges; the last line of a paragraph stays left.
    Justified,
}
```

### `Paragraph` and `Scale`

`Paragraph.justify: bool` becomes `Paragraph.align: TextAlign`, and `Scale.justify: bool` becomes
`Scale.align: TextAlign`. The existing `justify()` keeps its own path, and centre/right are a
post-shift applied after it:

```rust
// after the lines are broken, and after justify() for the Justified case:
for line in &mut lines {
    let shift = match paragraph.align {
        TextAlign::Left | TextAlign::Justified => 0.0,
        TextAlign::Center => (paragraph.measure - line.width) / 2.0,
        TextAlign::Right => paragraph.measure - line.width,
    };
    if shift > 0.0 {
        for word in &mut line.words {
            word.x += shift;
        }
    }
}
```

Two rules worth keeping in the tests:

- `Line::width` keeps meaning *how wide the line ended up*, not the measure — `justify()` is the
  only branch that sets it to `measure`. Shifting `word.x` is enough because the writer draws
  each word at `margin + word.x`.
- A centred paragraph centres its **last** line too. A justified one does not: that asymmetry is
  the whole difference between the two modes. `justify()` already skips the last line, and the
  shift above leaves it alone only for `Justified`.

### Bullet spacing

`Scale` gains `item_gap: f32`, `list()` reads it instead of `3.0`, and the box stays:

```rust
pub struct Scale {
    // ...
    /// The space after a paragraph.
    pub paragraph: f32,
    /// The space between two list items.
    pub item_gap: f32,
}
```

### The options and the file

`ConvertOptions` must stay `Eq`, so the points are integers — a slider does not produce `5,7 pt`
and `u16` keeps the derive, the same way `margin_mm` is a `u16`.

```rust
pub struct ConvertOptions {
    // ...
    /// How the body is set.
    pub align: TextAlign,
    /// The space between two list items, in points.
    pub item_gap_pt: u16,
}
```

`for_template` takes both from the template (`align` from `flow.justified`, `item_gap_pt` from a
new `Typeface::item_pt`), so a template still decides the default and the person overrides it.

`settings::DocConfig` persists them as `Option`s with `#[serde(default)]`, the pattern the four
flow switches already use — a `config.toml` written by 0.1.7 has no `align` key and must open on
the template's default, not on `Left` because that is the enum's default:

```rust
/// How the body is set; `None` follows the template.
pub align: Option<TextAlign>,
/// The space between two list items, in points; `None` follows the template.
pub item_gap: Option<u16>,
```

### Where each number lands

| | Fólio | Relatório | Control |
|---|---|---|---|
| alinhamento | justificado | esquerda | 3 chips (+ `Justificado` in 08) |
| entre pontos | 3 pt | 3 pt | slider 0–12 |
| entre parágrafos | 6,0 pt | 5,0 pt | proposal 03 |
| antes do título | h2 18 pt | h2 15 pt | proposal 04 |

`Scale.heading_before` is already fed from `spec.typeface.h2_before`; `h1_before` and `h3_before`
exist in `Typeface` and never reach the layout. That is proposal 04's whole cost: three fields
instead of one.

## The twelve controls

Numbered as in [`mockups/processar-propostas.html`](mockups/processar-propostas.html).

| # | Control | Effort | What it settles | |
|---|---|---|---|---|
| 01 | Alinhamento | layout | the request | **done** |
| 02 | Entre pontos | a field | the request | **done** |
| 03 | Espaço entre parágrafos | a field | the pair 02 leaves half done | **done** |
| 04 | Espaço antes dos títulos | a field | `h1_before`/`h3_before` never used | **done** |
| 05 | Cabeçalho e rodapé correntes | layout | «a mobília da página é só o número» — most of README's 6.38 % | **done** |
| 06 | Largura das colunas | layout | «equal table columns» | **done** |
| 07 | Hifenização | engine | «a hifenização está ausente» — the one that brings data, not code | next |
| 08 | Justificado (4.º botão) | a field | the Fólio must not lose what defines it | **done** |
| 09 | Recuo da primeira linha | engine | the same seam as 01 — one at a time | not now |
| 10 | Marcador e recuo da lista | a field | the same number as 02 to the eye | not now |
| 11 | Duas colunas | new engine | not a control; if it ever happens it is a template | not now |
| 12 | Pré-visualização fiel | layout | the control that makes 01–11 honest | **done** |

**What is left:** 07, hyphenation.

## The preview is the engine's now

Proposal 12 shipped with the rest, because without it the other four would have been controls
whose effect the window could only imitate.

`pages/processar.rs` no longer draws a page: `preview.rs` lays the specimen out with
`layout()` — the same function that produces the PDF — and draws the runs, rules and fills it
gets back. `specimen.rs` in `vnp-core` supplies the sample document, and the `Metrics` the
layout measures with is the window's own fonts, so the preview breaks its lines with the same
words, the same faces and the same measure as the file it is previewing.

Two consequences worth knowing:

- The preview is laid out **once per change of the conversion**, keyed by a hash of
  `ConvertOptions`. Every control invalidates it by existing, and a field added later cannot be
  forgotten here.
- The thumbnails are now **true size**: a 170-point-wide card shows an A4 page at 0.29, so body
  text is about 3 points of grey — which is what a page that size looks like. The modal is the
  readable surface, and it is the same layout at 430 points.

## What this does not do

- It does not centre headings or the title block. Those have their own alignment and the
  templates do not ask for a choice.
- It does not add hyphenation. A centred or right-aligned paragraph still overflows on a word
  wider than the measure, exactly as a left one does, and the engine's note at the top of
  `layout.rs` says so.
- It does not touch pagination. Alignment changes where a word sits on a line; the widow and
  orphan rule moves whole paragraphs and is unchanged.
- It does not change the PDF writer. The writer draws `Placed { x, y, .. }` and a shift is a
  different `x`.

## Tests

The geometry is tested where it is computed — `crates/core/src/docproc/layout.rs`, beside the
eight tests the breaker already had:

1. a left paragraph is what the engine always drew (the regression that matters most);
2. a centred paragraph's first line is shifted by half the leftover, and its last line is too;
3. a right paragraph's last line ends on the measure, and its first line does not;
4. a justified paragraph keeps its last line flush left while a centred one does not;
5. a word wider than the measure is left alone by every alignment rather than dragged into the
   margin.

The preview has its own five in `crates/ui/src/preview.rs`: the report is a cover, a contents and
a body; the reading template is one page with a title block; turning the cover and the contents
off gives two pages while a section break is on and one when it is off; centring moves the body's
runs inwards; and the item gap pushes the page down without touching the heading.

The file format is tested in `crates/core/src/settings.rs`: `align` and the three gaps round-trip
through `config.toml`, and an empty `[doc]` follows the template rather than the enum's default —
a file written before these keys existed must not silently un-justify every reading document.
