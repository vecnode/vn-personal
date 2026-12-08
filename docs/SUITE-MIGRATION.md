# Into the suite

**Status: suite 0.3.10 released; the PDF writer is the next step (0.4.0).** This file is the
handoff: what the suite already owns, what it genuinely lacks, the 0.4.0 seam, the duplications
worth collapsing, and what is half done.

## Where things stand

| | |
|---|---|
| Suite release | **vn-core 0.3.10** (0.3.9 was the first with `vn-doc`) |
| Suite `main` and `dev` | `662dd5d` — identical |
| This application | `dev` at `857567a`, resolving the suite at `v0.3.10` |
| In the suite now | `vn-doc` (pure, 68 tests), a table that measures, `widgets::switch` and `widgets::slider`, a gate that documents, a written release procedure |

Release procedure, now in the suite's `AGENTS.md`: squash the pull request into `main`, tag
`main`'s own commit, push the tag, reset `dev` to `main`. A tag cut on `dev` can never be released.

## Correction: what the suite already had

The previous version of this file said `vn-platform` lacked a runner and an instance lock, `vn-net`
lacked connectivity, and the suite had no Ollama client. **All three were wrong.** The suite has
them; this repository keeps its own copies in front of them.

| Crate | Already has | This repository uses its own |
|---|---|---|
| `vn-core` | `Load`, `Notice`, `Tone`, `JobId`, `JobOutcome`, `JobRow`, `Progress`, `LogEntry`, `bytes`, `time`, `search`, `text`, `output` | `vnp_core::state` re-declares `Load`, `Notice`, the job rows |
| `vn-platform` | `instance` (`InstanceGuard`, `request_wake`), `runner` (capture, streaming, kill, `hide_console`), `open`, `paths`, `store`, `git`, `walk`, `watch`, `autostart`, `detect`, `elevation`, `docker`, `hash`, `log`, `power` | `host/instance.rs` and `host/runner.rs` are thin `anyhow` adapters — **already delegating**; `host/browser.rs` is a policy over `open` |
| `vn-net` | `http::Client`, `download`, `connectivity`, `ollama::{Client, Model, Message, ChatReply}`, `github::{Repo, Release, Asset}`, `cache`, `install`, `local_server` | `host/ollama.rs`, `host/connectivity.rs`, `host/github.rs` — four clients where the suite has one |
| `vn-ui` | theme, widgets, icons, fonts, modal, chart, screen, brand, labels; **switch and slider since 0.3.10** | nothing for these |
| `vn-sys` | `Facts`, `disks`, `networks`, `kernel_version` | `host/sys.rs` wraps it |
| `vn-pdf` | the reader: bytes → pages of text | `host/reader.rs` is a policy over it (resolve inside `library/`, cap the page) |
| `vn-doc` | Markdown → blocks → pages, templates, options, specimen | `host/docproc` adds the writer and the file work |

## The real gaps — five

| # | Gap | Where it goes | Size |
|---|---|---|---|
| 1 | **The PDF writer, the faces and the book assembly** | `vn-doc` | 0.4.0 — one day |
| 2 | **The media downloader**: HTML `<video>` scanning, HLS playlists, the naming and cap rules | **`vn-media`**, on `vn_net::http` | one day |
| 3 | **The link probe**: `Range` + the ISO-BMFF atom walk | **`vn-media`** | half a day, after 2 |
| 4 | **A `Layout` painter**: draw a laid-out document with egui | `vn-ui` or `vn-doc-egui` | half a day |
| 5 | **The port scan** and **a device inventory** | `vn-net`, `vn-sys` | half a day each |

Nothing else is missing. Everything on the previous "lacks" list that is not in this table is
already in the suite.

## The duplications to collapse

This is the "abstract here so vn-personal uses it" work, and it is worth more than a new crate:

1. **`host/ollama.rs`** (12 KB) against `vn_net::ollama`. Compare the two clients: streaming
   NDJSON, the model list, the error shape. If the suite's is enough, the app's is deleted.
2. **`host/connectivity.rs`** against `vn_net::connectivity`. The app's adds three TCP probes and
   the adapter list; the suite has `check(host, port, timeout)` and `Reachability`. Decide whether
   the extra belongs in `vn-net` or only in the app.
3. **`host/github.rs`** against `vn_net::github`. The app backs up repositories; the suite models
   `Repo`, `Release`, `Asset`. Same question.
4. **`vnp_core::state`** against `vn_core::{Load, Notice, JobRow}`. `state.rs` mixes the
   application's state (`LibraryState`, `DownloadsState`) with generic vocabulary that the suite
   already declares.

Collapsing these is mechanical but needs a diff of behaviour before a deletion: a client that
looks the same may differ in timeouts or in how it reports a failure.

## The 0.4.0 seam

The writer turned out to be **pure** — `pdf::render(...)` returns `Vec<u8>`, the faces are
`include_bytes!`, and the only I/O in `vnp-host::docproc` is around the engine. So `vn-doc` stays
in the purity audit and there is no second crate. Four modules move: `font` (needs `harfrust`),
`outline`, `pdf` (needs `miniz_oxide`, already a suite dependency) and the assembly as `convert`.

```rust
let parts = read_and_measure(&sources)?;                        // vnp-host, I/O
let book  = vn_doc::convert::compose(&parts, &options)?;        // pure
let bytes = vn_doc::pdf::render(&book.layout, &book.frame, &book.fonts, &book.images, &book.metadata);
write_atomically(&output, &bytes)?;                             // vnp-host, I/O
```

The suite's three font files are **byte-identical** to this repository's, so the move cannot change
a single PDF; the corpus harness travels with the code that proves it.

## Order

1. **0.4.0** — the writer, as above; then delete the `vnp_core::docproc` facade.
2. **0.5.0** — `vn-media` (2), then the probe (3).
3. **0.6.0** — the painter (4), the scan and the devices (5).
4. **Alongside** — collapse the four duplications; each is its own pull request.

## Problems and half done things

1. **The facade is temporary.** `vnp_core::docproc` re-exports the engine under the paths every
   page imports. 0.4.0 deletes it.
2. **The Transferências page is behind its mockup.** The inspector, the probe and the open-feedback
   are designed in `docs/TRANSFERS.md` and `mockups/transferencias.html`; only "opening a file
   answers with a notice" is implemented.
3. **07 hyphenation is untouched.** Two tiers designed in `mockups/processar-restantes.html`: a
   manual soft hyphen (no data, shippable now) and automatic hyphenation (a pattern table per
   language — the one item that ships data).
4. **The preview and the PDF use two shapers** — egui's fonts against `harfrust` over the same
   bytes. They agree to within a fraction of a point. Once 0.4.0 lands, the preview can measure
   through `vn_doc::font`, which removes the drift entirely.
5. **`assets/screenshots/processar.png` is from 0.1.5** — the page has gained four alignment chips,
   three spacing sliders, two furniture switches and a real preview since.
6. **`vnp-core::state` mixes two kinds of thing** — the application's state and the suite's generic
   vocabulary. See duplication 4.
7. **The design board still marks 05 and 06 as "a seguir".** Both shipped: 05 here, 06 as
   `vn-ui`'s measurement. The sheet records the decision, not the state.
8. **The local suite gate needs `TMP`/`TEMP` inside the workspace** on Windows under this sandbox,
   or `link.exe` fails with `LNK1104`. An environment quirk, not a repository problem.
9. **`v0.3.8` never existed as a release.** This repository's log still has a commit titled "the
   suite is v0.3.8" — history, not a claim about what shipped.
