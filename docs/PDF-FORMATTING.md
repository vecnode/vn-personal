# PDF formatting

**Status: mockup, nothing implemented.** The design is
[`mockups/processar-format.html`](mockups/processar-format.html) with two stills
([`processar-format.png`](mockups/processar-format.png),
[`processar-format-centro.png`](mockups/processar-format-centro.png)) and the menu of further
controls is [`mockups/processar-propostas.html`](mockups/processar-propostas.html). This file is
the specification to implement from.

## What the page gains

Two controls, in the **Modelo** card, under *Margem · Corpo · Entrelinha* — the same row shape,
the same `chip` language the *Papel* and *Ligações* rows already use.

| Control | Shape | Default | Range |
|---|---|---|---|
| **Alinhamento** | three icon chips, a radio group | Esquerda | Esquerda · Centro · Direita |
| **Entre pontos** | one slider, `slider()` from `switch.rs` | 3 pt | 0–12 pt |

The alignment applies to **prose and list items**. Headings, the title block and the cover stay
left: a centred heading is a different design decision, and the templates do not ask for one.

> The request said the default today is centre. It is not: `Flow.justified` is a boolean, so the
> body is **justified** on Fólio and **left** on Relatório. There is no centre anywhere in the
> layout. The three buttons add centre and right, and **left** is the default because it is what
> the engine already produces for the template that ships as default. `Justificado` is the fourth
> option the Fólio template needs — see proposal 08.

## Why «entre pontos» is its own control

`Scale` has a `leading` (baseline to baseline) and a `paragraph` (space after a paragraph), and
the list has neither: the gap between items is the literal `3.0` in
`crates/core/src/docproc/layout/blocks.rs`:

```rust
self.blocks(&item.blocks, indent + marker_indent);
if (self.y - before).abs() < 0.01 {
    self.y += self.scale.leading;   // an item with no text still takes a line
} else {
    self.y += 3.0;                  // <- the number this control exposes
}
```

The three numbers are not the same thing and a person changing one expects the other two to stay
put:

- **entrelinha** — the distance between two lines *inside* one item;
- **entre pontos** — the distance between one item and the next;
- **entre parágrafos** — the distance after a paragraph, and after the whole list.

The control edits `3.0` and nothing else. The `self.scale.paragraph * 0.5` after the list is a
fourth number (proposal 03) and stays where it is.

## The engine changes

Pure, in `vnp-core`; the seam that turns options into a `Scale` is `scale_of` in
`crates/host/src/docproc.rs`.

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

| # | Control | Effort | What it settles |
|---|---|---|---|
| 01 | Alinhamento | layout | the request |
| 02 | Entre pontos | a field | the request |
| 03 | Espaço entre parágrafos | a field | the pair 02 leaves half done |
| 04 | Espaço antes dos títulos | a field | `h1_before`/`h3_before` never used |
| 05 | Cabeçalho e rodapé correntes | layout | «a mobília da página é só o número» — most of README's 6.38 % |
| 06 | Largura das colunas | layout | «equal table columns» |
| 07 | Hifenização | engine | «a hifenização está ausente» — the one that brings data, not code |
| 08 | Justificado (4.º botão) | a field | the Fólio must not lose what defines it |
| 09 | Recuo da primeira linha | engine | the same seam as 01 — one at a time |
| 10 | Marcador e recuo da lista | a field | the same number as 02 to the eye |
| 11 | Duas colunas | new engine | not a control; if it ever happens it is a template |
| 12 | Pré-visualização fiel | layout | the control that makes 01–11 honest |

**Recommended order:** 01 · 02 · 08 · 03 · 04 → 12 → 05 · 06 → 07.

Proposal 12 is the one to argue for first. The third column is drawn by hand today
(`draw_page` in `pages/processar.rs`): it is a picture of a page, not of *the* page. A button
whose effect cannot be seen in the preview is a button taken on faith — and the engine already
produces a `Layout` that a preview could draw run for run.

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

Pure, in `vnp-core`, beside the existing eight in `layout.rs`:

1. a left paragraph is byte-identical to today's (the regression that matters most);
2. a centred paragraph's first line is shifted by half the leftover, and its last line is too;
3. a right paragraph's last line ends on the measure, and its first line does not;
4. a justified paragraph keeps its last line flush left while a centred one does not;
5. a one-word line is never shifted into the margin;
6. `item_gap: 0.0` closes the gap and `6.0` doubles it, with the marker still on the item's
   first line;
7. a round trip through `DocConfig` keeps `align` and `item_gap`, and an empty `[doc]` opens on
   the template's defaults.
