# Moving the modules into the suite

**Status: step 1 (the pure half) shipped in 0.3.9.** The table measurement (0.3.8) proved the pipeline works: a change in
`vecnode/vn-core`, a tag, and a pin bump here, with both gates green. This file is the plan for
the rest, and it needs your agreement on one thing before any code moves: **what counts as "the
suite" and what is still this application**.

## The line

"Move every Rust module here into the suite" is the right instinct for everything that is
*reusable* or *security-sensitive*. It is the wrong instinct for two things, and the split below
is where I would draw it:

| | Suite | vn-personal |
|---|---|---|
| The document engine: model, layout, writer, templates | ✅ `vn-doc` | |
| The downloader and the link probe | ✅ `vn-media` | |
| The UI vocabulary, theme, fonts, widgets | already `vn-ui` | |
| Paths, opening files, the atomic store | already `vn-platform` | |
| Machine facts, disks, networks | already `vn-sys` | |
| **The settings schema** (`config.toml`'s shape) | | ✅ stays |
| **The pages, the `Action` enum, the worker** | | ✅ stays |
| **The window** (`vn-personal`'s `main`) | | ✅ stays |

The reason is not caution for its own sake. A crate in the suite may not know about a page, a
setting or a product decision: that is what makes it reusable by the launcher, finance and ranger.
`DocConfig` is vn-personal's file format; `Page::Processar` is vn-personal's navigation. Move
those into the suite and the suite becomes vn-personal with a shared name.

Everything security-sensitive *does* move, because that is where a single audited copy is worth
more than three private ones.

## What moves, in order

Each step is its own tag, and the corpus/tests travel with the code they test.

### 1 · `vn-doc` — the document engine

The biggest win and the one with the most tests already written.

| From | To |
|---|---|
| `vnp-core/docproc/{model, layout, template, specimen}` | `vn-doc/src/{model, layout, template, specimen}` |
| `vnp-core/docproc.rs` (`ConvertOptions`, `TextAlign`, `Paper`) | `vn-doc/src/options.rs` |
| `vnp-host/docproc/{font, outline, pdf}` (the writer) | `vn-doc/src/{font, outline, pdf}` |
| `vnp-host/docproc.rs` (Markdown → blocks, the assembly) | `vn-doc/src/convert.rs` |
| `crates/host/tests/corpus.rs` | `vn-doc/tests/corpus.rs` |

`vn-doc` is two classes in one crate, as `vn-platform` already is: the model, the layout and the
options are **pure** (no clock, no thread, no socket, no `HashMap` — the suite audits this); the
writer and the converter own bytes and files. If the audit wants them apart, they split into
`vn-doc` (pure) and `vn-doc-pdf`, and the split is mechanical.

The bundled faces move too: `vn-ui` already carries `assets/fonts/` in the suite repository, so the
writer measures with the same files the window draws with — which is also the truth the preview
relies on today.

### 2 · `vn-media` — the downloader and the probe

| From | To |
|---|---|
| `vnp-host/media.rs` (rustls, the HTML scanner, the HLS reader) | `vn-media/src/download.rs` |
| `vnp-core/downloads.rs` (what counts as a media file) | `vn-media/src/media.rs` |
| the probe, when it is written | `vn-media/src/probe.rs` |

This is the crate the security argument is about: one place where an address is validated, one
place where a body is capped, one place where a file is named. It is a platform-class crate (it
opens sockets), so it does *not* sit under the pure-crate audit — but it keeps the rules that
matter: no C, one TLS stack, no `Command`.

### 3 · The application shrinks

When 1 and 2 land, `crates/core` and `crates/host` hold only what the application itself means:
the settings schema, the state the pages read, the native task list, the reader, Ollama, Git,
GitHub, the port scan. Those can follow in the same pattern (`vn-ai`, `vn-scan`, `vn-reader`) or
stay — the test is whether a second application would want them.

## What each move must keep

- **The pure/impure line.** The layout takes a `Metrics` and never touches a file; the writer
  owns the bytes. That is why the preview can lay a page out without a PDF.
- **The tests move with the code**, not after it. The 8 line-breaker tests, the 18 furniture and
  pagination tests, the corpus harness.
- **The budgets**: `vn-pdf` caps a page before `hayro` allocates; `vn-media` caps every body. A
  moved crate that loses its cap is a security regression dressed as a refactor.
- **The suite's audits**, which are stricter than this repo's: no clock, thread, lock or hash map
  in the pure crates; no socket in the application graph; no mojibake; every declared dependency
  used.

## What this costs

- **Two repositories, one change.** Every step is a suite commit, a tag, a pin bump here, and two
  green gates. The table change took one cycle; the engine will take several.
- **Compatibility.** `vn-ui` and `vn-platform` are used by three other applications. `vn-doc` and
  `vn-media` are new, so their first release is free; their second is not.
- **A version bump on every move.** The suite releases all crates together, so `0.4.0` should be
  the release that carries `vn-doc`, not one crate at a time.

## What has shipped

- **vn-core 0.3.8** - `widgets::table` measures its cells; the columns follow their content.
- **vn-core 0.3.9** - `vn-doc` holds the model, the layout, the templates, the specimen and
  the options, with their 68 tests. It is in the suite's purity audit.
- **vn-personal 1d726a7** - the engine is imported from `vn-doc`; `vnp_core::docproc` is a
  facade that re-exports it, so no page changed. `pulldown-cmark` left this crate with the
  parser, and the core's tests went from 100 to 32 - which is exactly what moved.

## The next thing I would do

Start step 1 with the **pure half only** — `model`, `layout`, `template`, `specimen`, `options`,
and their tests — and leave the writer behind for a second commit. That half has no I/O, no
assets and no fonts, so it proves the split without dragging the writer's asset story along, and
`vnp-host` keeps converting through it while the writer waits.

That step is done. The writer follows in `0.4.0`: `font`, `outline`, `pdf` and the Markdown
converter in `vnp-host`, with the bundled faces, because the writer measures with the same
files the window draws with. After it lands, `vnp_core::docproc`'s facade can go: the pages
import `vn_doc` directly, and this crate keeps only the report and the prompt.
