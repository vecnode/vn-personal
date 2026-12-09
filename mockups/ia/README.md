# IA — the conversation page

A design record for the mockup in this folder. The page is the one `crates/ui/src/pages/tools.rs`
draws today: an endpoint card, a model strip, a download field, and then a chat box at the bottom.
This replaces that stack with one conversation and puts the Ollama facts beside it — the shape of a
harness (transcript, tool calls inside the turn, a composer that stays put), drawn with vn-personal's
own chrome, palette and type.

Files: `wide.html` (empty, conversation, dark — 1400 × 900 each) and `narrow.html` (980 × 760,
Ollama offline, panel folded into the page header). `mockup.css` holds the tokens. Rendered at
1400 × 900 CSS px, 2×: `ia-empty.png`, `ia-conversation.png`, `ia-dark.png`, `ia-narrow.png`.

One CSS pixel is one egui point at 100 % zoom.

## What changes, and why

- **The page is the conversation.** The transcript takes the vertical space, the composer is pinned
  under it, and the page header keeps its title and sentence. Nothing scrolls under a form any more.
- **The facts move to the side.** Endpoint, status, the model list, the download field and
  "Atualizar" become a 360-point panel. The model chips stop being a wrapped strip of pills across
  the page and become rows a person reads down.
- **Turns read as prose, not cards.** Today every turn is a bordered card with a severity tag; five
  turns become five boxes of equal weight. Here a person's turn is a bubble on the right and the
  model's answer is text on the page, with one quiet line above it saying which model answered and
  when.
- **A tool call is a row inside the turn that asked for it**, as the page already promises.
  Collapsed it is one line — name, what it found, how long it took. Expanded it is the result in
  monospace, beside the question that caused it.
- **The empty state teaches the three questions the page is for** (what is running, what takes
  space, what a log says) and fills the composer when one is clicked; it does not send.
- **The composer carries the two things a chat needs**: which model will answer, and what that
  model can do ("com ferramentas" / "sem ferramentas" / "sem modelo"), plus `Enter envia`.

## Geometry

| | |
|---|---|
| Window | 1400 × 900 (start), 980 × 760 (min) |
| Rail | 264, unchanged; the page starts at `content_margin` 20 / 16 |
| Page header | the one `vn-shell` draws: heading 21, sentence 11.5, hairline, 16 below |
| Columns | transcript 660 · gap 20 · panel 360 (content 1096 at 1400) |
| Composer | 660 wide, radius 10, 1 px `border_2`, one soft shadow; bar 30 high |
| Panel | radius 6, 1 px `border`, 14/16 padding, self-starting (not stretched) |
| Tool row | 44 collapsed, 44 + result expanded; icon tile 22, radius 5 |
| Model row | 34; selected = `accent_bg` with a check, no border |

Type on the suite's scale only: 21 / 17 / 13.5 / 12.5 / 12 / 11.5 mono / 11 micro. The page's
smallest text is 11 (`cnote`, badges) — nothing below the floor.

Colour uses the existing tokens and nothing new: transcript text `text`, secondary `text_3`, meta
`text_4`, accent for the selected row / send button / model dot, `tool` violet only for the tool tag
and the tool icon (a tag, never a status), `ok` with a word for "ligado", `warn` for offline.

## The four states

1. **Empty** — the heading, one sentence, three openers. Centred in the transcript, composer live
   but Send disabled until there is text (`ia-empty.png`).
2. **Populated** — turns grow from the composer upwards; the newest answer sits just above it. Tool
   rows live inside the turn (`ia-conversation.png`, `ia-dark.png`).
3. **Busy** — not drawn. One line above the composer: spinner + "O modelo está a pensar…", Send
   disabled while it runs. There is no cancel action on this page today, so it shows no Stop button;
   adding one means adding an `Action`.
4. **Unavailable** — the panel turns to `warn` with "Ollama não está a responder", the host and
   "Tentar outra vez"; the conversation area shows the same as a card when the panel is folded away,
   and the composer is disabled with "sem modelo" (`ia-narrow.png`).

Below 1180 window width the panel would leave the transcript under 560 points, so it folds into an
**Ollama** button in the page header (`View::header_tools`, which the chrome already offers and
`Page::Ai` does not use yet) and its content opens as a window. The composer keeps the model
picker, so nothing about the conversation becomes unreachable.

## Mapping to the code

| Mockup | Today |
|---|---|
| `IA` heading, sentence, hairline | `vn-shell` `page_header`, unchanged |
| Endpoint, `4 modelos · 4 com ferramentas`, Atualizar | `tools::ai` lines 43–60 → panel |
| Model rows | the chip strip at 70–85 → `AiSelectModel` |
| `Descarregar` input + button | 87–105 → `AiPull` |
| Turn list | `turn_card` 162–196 → a turn, not a card |
| Tool rows | `ChatTurn.tools` (always empty today, see below) |
| Composer | 135–158 → pinned; `AiChat`, `AiReset` |
| `Enter envia` | today the page says "Enter não envia: usa o botão" |
| "Ollama" header button (narrow) | new: `Window` field + a branch in `header_tools` |

Only one new `Action` is needed (the panel toggle); everything else is a page that draws the same
`World` differently. The panel's content is also the one popover, so it should be one function
called from both places.

## What was built

The page is `crates/ui/src/pages/ollama.rs` (the old `tools::ai` and `turn_card` are gone).

- **Layout** as drawn: transcript 660, gap 20, panel 360; the composer pinned with its
  height measured a frame ahead (`Window::ai_composer`), the transcript a height-claiming
  `ScrollArea`. Below 940 of content width the panel folds into the header's **Ollama**
  button (`Window::ollama_open`), and the same `panel()` draws as a window.
- **Turns** are a bubble on the right and prose on the page. `ChatTurn::model` was added to
  `vnp-core` so the line above an answer names the model that gave it, not the one selected
  now; `worker.rs` fills it with the model the turn was sent to.
- **The composer** sends on `Enter` (Shift+Enter breaks the line), shows whether the model
  can call tools, and carries the model picker.
- **The three openers** write into the composer and focus it.
- **Tests**: the conversation with its tool row and clock, the fold, the panel opened as a
  window, the offline state, the clock parser and the fold threshold
  (`cargo xtask ci` covers formatting, the four audits, clippy and every suite).

Captured from the running build: `shot-ia-live.png` (1400 × 900) and
`shot-ia-narrow-live.png` (980 × 760, folded).

## What is still not built

- **The tool loop.** `worker.rs` sends `tools: Vec::new()` and `Client::chat` is a plain
  completion, so `ChatTurn::tools` is always empty. The rows draw whatever is in it, one
  line each, with no expander — the structured name/summary/result row waits for the runner.
- **No conversation history on disk.** One conversation, in memory; `AiReset` forgets it.
- `assets/screenshots/ai.png` still shows the old page and should be refreshed.

## Decisions taken

- The panel stays on the right at 360 and folds below 940 of content width; the composer
  keeps the model picker either way.
- An opener fills the composer rather than sending, so the sentence can be finished.
- Tool rows ship only when the runner fills them; the page never invents a call.

