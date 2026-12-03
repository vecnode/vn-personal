# The interface

The window's rules. `crates/ui/src/theme.rs` holds the values, `widgets.rs` the shapes and
`app.rs` the shell; this file says what those values are for.

## Two palettes, one product

The window draws in the **light** palette or the **dark** one. The choice is a preference:
it is made on Definições, stored in `config.toml` as `ui.theme`, and read back by the next
launch. **Light is the default.** The system's dark mode never repaints the window, because
the preference is pinned rather than followed.

`theme::apply` sets the egui theme preference as well as the visuals. The native title bar
is the one surface the application paints no pixels on; `theme::refresh_window_theme` sends
it the palette once the window is up and focused, which is what makes a dark window open
with a dark title bar on a light desktop.

Both palettes are measured by the same tests: 4.5:1 for every text pair, 3:1 for a control
boundary and the scroll bar, and nothing below 11 points.

## The verdigris

Only the accent family differs from the suite's shared palette; the surfaces, borders,
text, `ok`, `warn`, `danger` and `slate` tokens are the suite's tested set.

| Token | Light | Dark | Use |
|---|---|---|---|
| `accent` | `#0F766E` | `#5EEAD4` | nav selection, primary buttons, links |
| `accent_2` | `#115E59` | `#99F6E4` | the primary button's hover |
| `accent_fg` | `#FFFFFF` | `#062B27` | text on an accent fill |
| `accent_bg` | `#ECFDF5` | `#0E2A28` | the selected rail row, a tinted card |
| `accent_border` | `#99F6E4` | `#1E4E49` | a tinted card's border |
| `tool` | `#7C3AED` | `#C4B5FD` | the `[MCP]` tag, never status |

White on verdigris is 5.47:1 and is the default for a label on an accent button; ink on
verdigris is 3.55:1 and is never used for text. **The accent is identity and navigation,
never status**: a teal button and a green "pronto" pill are never asked to mean the same
thing.

## Type

Inter is the proportional face and JetBrains Mono the monospaced one; both are embedded
(SIL OFL 1.1), so the window looks the same on a machine with no fonts installed.

| Token | Size | Use |
|---|---:|---|
| `PAGE_HEADING` | 21 | the page's own heading |
| `SECTION_TITLE` | 17 | a section inside a page |
| `FIGURE` | 24 | the one number a page is about |
| `FIGURE_SMALL` | 18 | a figure inside a card |
| `FIGURE_ROW` | 16 | one of several figures |
| `BODY` | 13 | prose, table rows, rail labels |
| `BODY_SMALL` | 12.5 | secondary prose, buttons |
| `CAPTION` | 12 | captions and hints |
| `MICRO` | 11 | uppercase, tracked: group headings and badges |
| `MONO` | 11.5 | paths, commands, log lines |

## The rail

The rail is **264 points**, the fill of the top bar rather than of the page, and lists the
pages in four parts:

- **Geral** — Resumo, Atividade.
- **Aplicações** — Aplicações, Docker, Documentos, Transferências.
- **Ferramentas** — IA, Bibliografia, Rede, Sistema, Tarefas.
- **Apoio** — MCP, Definições, Sobre.

The row is 32 points high, full-bleed, with a 15-point icon at 18 and the label at 43. The
selected row is the accent tint with a 3-point accent bar on its left edge; hover is the
quieter surface. Rows have no rounded corners.

A count sits at the right edge of the rows that measure something: running applications,
running containers, documents, installed models, unread activity. A count is a fact, not a
score. A row with no measurement shows no badge.

The foot is 64 points: the lock and "Dados só neste computador", then the version and
"sem telemetria".

The rail does not scroll. `WINDOW_MIN` is measured so every page stays reachable; a page
added without room fails the render review before its button disappears under the foot.

## The window

`WINDOW_START` is 1400 × 900 and `WINDOW_MIN` is 980 × 760. Page content is capped at
1440 points and scrolls vertically only. The scroll bar is solid and eight points wide, and
its handle clears 3:1 against both the page and a card.

The header is a page title and one sentence saying what the page is for. A filter field
sits on the right of the pages that have a list (Atividade, Documentos).

A page's figures are a strip of compact tiles, three to five across, not a stack of
full-width rows: the number leads the tile, the sentence under it says what it counts, and
the page below it starts where a person expects. `widgets::kpi_tiles` is the strip;
`kpi_rows` remains for a page whose figures are the argument rather than a status line.

## The four states

Every page draws four, and the review checks each one:

1. **unavailable** — Docker is not installed, Ollama is unreachable, there is no repository,
   no Zotero: the reason and the next action, never zeros that look like data.
2. **empty** — running, nothing to show: what was checked, never "all clean".
3. **busy** — a job running: the live line, a cancel button, and the rest of the page still
   works.
4. **populated** — the real table, cards or conversation.

## Destructive actions

A host-wide action (prune, stop all, remove containers, remove images) and a script that
changes the machine open a dialog that names the exact command and asks for the word
`yes`. A per-application stop or restart is a dialog with a plain confirmation, because the
container's data stays where it is. The window never elevates itself.

## The mark

The suite's girdled crystal, twenty-four units, `2.914` stroke, on the ink tile, with the
verdigris inlay. It is drawn as vectors in `crates/ui/src/brand.rs`: the header uses
`tile_inline`, the window icon is rasterised from the same geometry at 64 px, and the
source assets are in `assets/logo/`. `BRAND.md` is the design record, including the
contrast table.
