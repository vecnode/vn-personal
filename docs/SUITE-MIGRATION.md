# Into the suite

**Status: 0.3.9 is released; the PDF writer is the next step (0.4.0).** This file is the handoff:
what has moved, what the suite still lacks, what 0.4.0 is now that the writer's shape is known,
and the things that are half done.

## Where things stand

| | |
|---|---|
| Suite release | **vn-core 0.3.9**, published, with `vn-core-0.3.9-universal.zip` and `SHA256SUMS.txt` |
| Suite `main` and `dev` | both `91ef589` — identical, no `backup/*` branches left |
| Suite tag | `v0.3.9` → `91ef589`, which is on `main` |
| This application | `dev` at `17edbea`, resolving the suite at `91ef589d` |
| In the suite now | `vn-doc`: model, layout, template, options, specimen — 68 tests, **pure** (in the audit) |
| Also in 0.3.9 | `vn-ui::widgets::table` measures its cells instead of sharing the room equally |

`v0.3.8` was tagged and withdrawn: the release job refuses a tag that is not on `main`, the ruleset
allows squash merges only, and a squash produces a new commit — so a tag cut on `dev` can never be
released. Its one change folded into 0.3.9. **Release procedure from now on: merge the PR
(squash), then tag `main`'s commit, then push the tag.**

## What the suite has, and what it lacks

| Crate | Has | Lacks, for vn-personal |
|---|---|---|
| `vn-core` | log, time, bytes, notice, output | — |
| `vn-doc` | Markdown → blocks → pages, templates, options, specimen | **the PDF writer, the faces, the book assembly** (0.4.0) |
| `vn-pdf` | a reader: bytes → pages of text | nothing needed |
| `vn-platform` | paths, open, atomic store, archive | a **cancellable command runner**, a **single-instance lock** |
| `vn-net` | the release installer's network | **the port scan and the connectivity check** |
| `vn-ui` | theme, widgets, icons, fonts, modal, charts, canvas | a **switch and a slider**, and a **`Layout` painter** for document previews |
| `vn-sys` | disks, networks, kernel | a **device inventory** (peripherals) |
| — | — | **`vn-media`**: the downloader, the media rules, the probe |
| — | — | **an Ollama client** (only if a second application wants one) |

## The revised 0.4.0 — and why it is smaller than planned

The plan said `vn-doc` would stop being pure when the writer arrived, and move out of the purity
audit. Reading the writer first changes that:

- `pdf::render(...)` returns **`Vec<u8>`**. It writes no file.
- `font.rs` reads its faces with **`include_bytes!`** and shapes with `harfrust`. No file, no system
  font lookup.
- The only I/O in `vnp-host::docproc` is *around* the engine: walking folders, reading Markdown,
  decoding images, probing the output folder, writing the bytes through a temp file.

So **`vn-doc` stays pure, and there is no second crate.** 0.4.0 adds four modules to it:

| From `crates/host/src/docproc/` | To `vn-doc` | Needs |
|---|---|---|
| `font.rs` — the three faces, metrics, kerning | `font.rs` | `harfrust` (new workspace dep) |
| `outline.rs` — front matter, heading numbering | `outline.rs` | — |
| `pdf.rs` — `Layout` → bytes | `pdf.rs` | `miniz_oxide` (already a suite dep) |
| `docproc.rs`'s `compose` — parts → `Layout` + metadata | `convert.rs` | — |

**The seam** is one call each way, and the app keeps every path:

```rust
// the application reads and measures; the engine decides nothing about files
let parts: Vec<Prepared> = read_and_measure(&sources)?;      // vnp-host
let book = vn_doc::convert::compose(&parts, &options)?;       // pure
let bytes = vn_doc::pdf::render(&book.layout, &book.frame, &book.fonts, &book.images, &book.metadata);
write_atomically(&output, &bytes)?;                           // vnp-host
```

**One guarantee worth stating:** the suite's three font files are **byte-identical** to this
repository's (same SHA-256). The writer measures with the same bytes the window draws with, so the
move cannot change a single PDF — the corpus harness is the proof, and it travels with the writer.

**Two things the writer needs that the plan did not mention:**

- `image` stays here. `pdf::Image { width, height, rgb }` is already the input type, so the app keeps
  decoding and `vn-doc` gains no image dependency.
- `vnp-core::docproc`'s facade is what makes this cheap: after 0.4.0 the pages can import `vn_doc`
  directly and the facade shrinks to `ConvertReport`, `ConvertedFile` and `FolderPrompt`.

## The inventory: every module, and where it belongs

| Module today | Destination | Why |
|---|---|---|
| `core/docproc::{model, layout, template, specimen, options}` | `vn-doc` | **done (0.3.9)** |
| `host/docproc::{font, outline, pdf}` + `compose` | `vn-doc` | 0.4.0 — pure, byte-identical output |
| `host/docproc` discovery, reading, image decode, write | stays | paths are the application's policy |
| `host/media.rs`, `core/downloads.rs` | **`vn-media`** | the security-sensitive one: one address check, one cap, one naming rule |
| the probe (not written) | **`vn-media`** | same rules as a download, by construction |
| `ui/switch.rs` (switch + slider) | `vn-ui` | two widgets every suite application draws |
| `ui/preview.rs` (a `Layout` drawn with egui) | **`vn-doc-egui`** or `vn-ui` | an invoice preview is the same job |
| `host/runner.rs` (cancel kills the group) | `vn-platform` | an application that spawns a process must not be the only one that knows how to stop it |
| `host/instance.rs` (single window) | `vn-platform` | same |
| `host/net.rs` (port scan), `connectivity.rs` | `vn-net` | the suite already owns the network |
| `host/peripherals.rs` | `vn-sys` | it is a machine fact |
| `host/ollama.rs` | **`vn-ai`** — only if a second app wants it | otherwise it is this app's client |
| `host/reader.rs` | stays | it is a policy over `vn-pdf`: resolve inside `library/`, cap the page |
| `core/settings.rs` | stays | `config.toml`'s shape is this product's |
| `core/state.rs`, `core/tasks.rs` | stays, minus the generic half | `Load`, `Notice`, `JobRow` are UI vocabulary |
| `ui/actions.rs`, `ui/pages/*`, `ui/world.rs`, `ui/app.rs`, `apps/*` | stays | the pages, the worker, the window |

## Order

1. **0.4.0** — the writer, as above. One suite tag, one pin bump, then delete the facade.
2. **0.5.0** — `vn-media`: the downloader and the media rules. The probe is a second commit in the
   same crate.
3. **0.6.0** — the small ones, cheapest first: `vn-ui` switch/slider, `vn-platform` runner and
   instance, `vn-net` scan, `vn-sys` peripherals.
4. **Optional** — `vn-ai`, and the `Layout` painter.

## Problems and half done things

1. **The facade is temporary.** `vnp_core::docproc` re-exports `model`, `layout`, `specimen` and the
   engine types. It is the reason no page changed in 0.3.9, and it is the first thing 0.4.0 deletes.
2. **The suite's CI never documents a crate.** The 0.3.9 release was the first thing to run
   `cargo doc -D warnings`, and it found two broken links. A `cargo doc --workspace --no-deps` step
   belongs in `.github/workflows/ci.yml`.
3. **The release procedure is not written down.** It is enforced by `release.yml` and cost an hour
   today. One line in the suite's `AGENTS.md`.
4. **07 hyphenation is untouched.** Designed in `mockups/processar-restantes.html` in two tiers:
   a manual soft hyphen (no data, shippable now) and automatic hyphenation (a pattern table per
   language, the one thing on that list that ships *data*).
5. **The Transferências page is still the old one.** The inspector, the probe, the per-user folder
   question and the open-feedback are designed in `mockups/transferencias.html` and
   `docs/TRANSFERS.md`; only the "opening a file answers with a notice" part is implemented.
6. **`assets/screenshots/processar.png` is from 0.1.5.** The page has gained four alignment chips,
   three spacing sliders, two furniture switches and a real preview since.
7. **`vnp-core::state` mixes two kinds of thing**: the application's state (`LibraryState`,
   `DownloadsState`) and generic vocabulary (`Load`, `Notice`, `JobRow`). The generic half belongs
   in the suite, and that is a `vnp-app` split nobody has drawn yet.
8. **The preview measures with egui's fonts and the PDF with `harfrust`'s tables.** They agree
   because the files are the same, but the two shapers are not one shaper; a line can differ by a
   fraction of a point at the edge. The modal is a preview, not a proof.
9. **The design board still marks 05 and 06 as "a seguir".** Both shipped (05 in this repository,
   06 as `vn-ui` 0.3.8); the sheet is a record of the decision, not of the state.
10. **`docs/PDF-ENGINE.md`'s "321 crates"** was corrected to 476 today; the historical 381 → 321 line
    stays because it describes the 0.1.7 cutover at the time it happened.
11. **The local suite gate needs `TMP`/`TEMP` inside the workspace** on Windows under this sandbox,
    or `link.exe` fails with `LNK1104`. An environment quirk, not a repository problem.
12. **`v0.3.8` never existed as a release.** This repository's log still has a commit titled "the
    suite is v0.3.8" — history, not a claim about what shipped.
