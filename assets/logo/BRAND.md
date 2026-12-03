# The vn-personal mark

A girdled crystal, shared with every application in the vecnode/vn suite. The lines are
vn-launcher's; the colour inside is personal's.

The suite keeps one mark and changes one thing per application: the **inlay**, the colour
that fills the facets. vn-launcher leaves it empty, vn-ranger fills it with ember,
vn-finance with cobalt, and vn-personal with **verdigris**. A new application gets the same
crystal and a new inlay; it does not get a new shape, a rotation, an outline variant or a
different gradient direction.

`MANIFEST.toml` is the machine-readable record: every palette value, every proportion and
the SHA-256 of every file in this folder.

## Construction

The mark lives on the same 24-unit grid as vn-launcher, so the four cannot drift apart:

- hexagon vertices: `(12,2.8) (20.8,7.4) (20.8,16.6) (12,21.2) (3.2,16.6) (3.2,7.4)`;
- crown ridge: `(3.2,7.4) → (12,12) → (20.8,7.4)`;
- spine: `(12,2.8) → (12,21.2)`;
- girdle: `(12,15.4) → (3.2,16.6)` and `(12,15.4) → (20.8,16.6)`;
- stroke: `2.914` units, round caps, round joins;
- facets: six, separated by the crown ridge, the girdle and the spine.

Every endpoint sits on a hexagon vertex or on the spine. The inlay is one hexagon fill
beneath the linework, so the ridges stay crisp and the facets read as one crystal.

The inlay is a vertical gradient: `#5EEAD4` at the crown, `#0F766E` at 55%, `#0B4F4A` at
the base. The crown catches the light; the base sits deeper.

## The verdigris

Verdigris is the blue-green patina copper takes on when it is left to the weather — the
colour of an old library roof, a bronze handle, a page that has been kept. It reads as
*archive* rather than *alarm*, which is what this application is.

| Token | Value | Use |
|---|---|---|
| Verdigris highlight | `#5EEAD4` | Top of the inlay; the window's dark-mode accent |
| Verdigris | `#0F766E` | The window's light accent; the suite colour for this application |
| Verdigris deep | `#0B4F4A` | Bottom of the inlay |
| Ink | `#0B0D10` | Linework on light; the application tile |
| Paper | `#FFFFFF` | Linework on dark |
| Tool violet | `#7C3AED` | The MCP tag only, never the mark |

The middle stop **is** `theme::accent` in `crates/ui/src/theme.rs`, and the highlight is
that file's dark-mode accent. The mark and the interface are therefore the same colour by
construction.

## Contrast

Measured with the WCAG relative-luminance formula, on the pairs this asset set uses:

| Pair | Ratio | Verdict |
|---|---:|---|
| White `#FFFFFF` on verdigris `#0F766E` | 5.47:1 | AA for normal text |
| Verdigris on paper `#F7F8FA` | 5.15:1 | AA for normal text |
| Verdigris on its tint `#ECFDF5` | 5.20:1 | AA for normal text |
| White on verdigris deep `#0B4F4A` | 9.41:1 | AAA for normal text |
| Verdigris highlight on ink `#0B0D10` | 13.15:1 | AAA for normal text |
| Verdigris on ink | 3.55:1 | Non-text only: the inlay against the tile |

White on verdigris is the default for small labels; ink on verdigris is 3.55:1 and is never
used for text. A 13 px ink label on the accent fails, exactly as it does on finance's
cobalt.

Colour is identity, not status. The mark stays verdigris whether Docker is up or down.
Status has its own semantic colours (`ok`, `warn`, `danger`) and always carries a word.

## Clear space

Keep a margin of **6 units** on every side, one quarter of the mark's 24-unit height. At
1024 px that is 256 px; at 24 px it is 6 px. Nothing enters that margin: no text, no badge,
no border, no other mark.

The application tile's own ink square is the exception: the tile may touch the margin of
the surface it sits on, but the crystal inside it still keeps its clear space within the
tile.

## Minimum sizes

| Asset | Digital | Print |
|---|---:|---:|
| Bare mark (`vn-personal.svg`, `vn-personal-white.svg`) | 32 px | 12 mm |
| Application tile (`vn-personal-app-512.png`) | 16 px | 6 mm |

Below 32 px the dark inlay under dark linework loses its hue. The tile has no such problem:
the ink square gives the eye a solid silhouette at any size.

## Which file to use

| Family | For |
|---|---|
| `vn-personal.svg`, `vn-personal-512.png` | Light backgrounds. Ink linework, verdigris inlay, transparent canvas. |
| `vn-personal-white.svg`, `vn-personal-white-512.png` | Dark backgrounds. White linework, verdigris inlay, transparent canvas. |
| `vn-personal-app.svg`, `vn-personal-app-512.png` | An application icon: the mark on the suite's ink tile, with white ridges; the corners outside the tile are transparent. |
| `preview-light.html`, `preview-dark.html`, `preview-app.html` | Page-sized visual references. They are not the rendering source. |

If a target takes raw bytes rather than a file, the window builds the icon itself from
`crates/ui/src/brand.rs` — the same geometry and colours, rasterised at 64 px at start-up,
so the title bar, the header and the source assets cannot disagree.

## Using it

**Do**

- put the light mark on paper and the white mark on ink;
- use the application tile for a taskbar, a window, a store listing or a favicon;
- keep the clear space and the proportions;
- pair the mark with the name in text when the mark is small;
- use white on verdigris for small labels and buttons.

**Do not**

- rotate, skew, stretch, crop, outline, bevel or add a shadow to the mark;
- recolour the inlay, or change its gradient direction;
- use the mark as a repeating pattern, a texture or a loading spinner;
- put the bare mark on a busy photograph or a low-contrast background;
- set ink text on verdigris below 24 px;
- use the mark to imply an audit, a filing or an approval it did not perform;
- redraw the facets. The geometry is the suite identifier; a new application changes the
  inlay, not the crystal.

## Regenerating

The SVGs are the source of truth. The current PNGs were rendered at 512 × 512 from the
SVGs in a headless browser with a transparent default background, so the mark sits on the
README's own surface and the application tile keeps only its rounded square. The
`preview-*.html` pages remain as page-sized visual references. A future `cargo xtask logo`
will own every size, the `.rgba` files and `MANIFEST.toml`, as it does in the other two
applications.

## Licence

AGPL-3.0-only, like the rest of the repository — see [`../../LICENSE`](../../LICENSE). The
mark is original vecnode work and contains no third-party asset.
