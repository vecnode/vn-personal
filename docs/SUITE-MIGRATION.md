# Into the suite

**Status: suite 0.4.2 is built locally; the five gaps are closed.** This file is the handoff:
what the suite owns, what it gained, the seam each release drew, the duplications still
standing, and what is half done.

## Where things stand

| | |
|---|---|
| Suite release | **vn-core 0.4.3** (0.4.0–0.4.3 tagged on `dev`; push the tags to publish) |
| This application | `dev`, resolving the suite at `v0.4.3` |
| Closed here | the writer and the book (0.4.0), the media reader and the probe (0.4.1), the painter, the port scan and the device inventory (0.4.2), the Ollama client (0.4.3) |

Release procedure, in the suite's `AGENTS.md`: squash the pull request into `main`, tag
`main`'s own commit, push the tag, reset `dev` to `main`. A tag cut on `dev` can never be
released; the tags above are local until the work lands.

## The five gaps, closed

| # | Gap | Where it went | What it replaced here |
|---|---|---|---|
| 1 | **The PDF writer, the faces and the book** | `vn-doc` 0.4.0 — `font`, `outline`, `pdf`, `convert` | `vnp-host::docproc`'s three modules and its `compose`; `vnp_core::docproc`'s re-exports are gone |
| 2 | **The media downloader** | `vn-media` 0.4.1 — `page`, `hls`, `naming`, `download` | the format half of `vnp-host::media`; the HLS total cap and the missing `.part` rename are fixed by construction |
| 3 | **The link probe** | `vn-media` 0.4.1 — `probe` | nothing yet: the Transferências card still has to call it |
| 4 | **The Layout painter** | `vn-ui` 0.4.2 — `document::{Paper, draw}` | the drawing half of `vnp-ui::preview` |
| 5 | **The port scan and the device inventory** | `vn-net` 0.4.2 — `scan`; `vn-sys` 0.4.2 — `devices` | `vnp-host::net`'s plan and worker loop; `vnp-core::peripherals` |

The transport seam is the one deviation from the earlier sketch. `vn-media` does not use
`vn_net::http`: the suite's `ureq` client cannot prove vn-personal's guarantees (every
address checked before the connect, every redirect rechecked, a public-address-only policy).
`vn_media::Fetch` is one `GET` method the application implements, so the formats are shared
and the socket policy stays where it can be proved. `vn-net`'s `ureq` was moved to
`rustls-no-provider` with the RustCrypto provider in the same release, so adding `vn-net`
for the port scan did not add a second TLS stack or `ring`.

## The duplications, contrasted

The rule was "contrasted behaviour first, deletion second". Three of the four turned out to
be a contrast rather than a duplicate, and the documentation is the deliverable for those.

| # | The application's copy | The suite's | Decision |
|---|---|---|---|
| 1 | `host/ollama.rs`: a hand-written HTTP/1.1 client, chunked decoding, `/api/pull` NDJSON, `/api/show` for tools | `vn_net::ollama`: `/api/tags`, `/api/version`, `/api/chat`, `/api/generate` — no pull, no tools, one 25-second budget for every call | **Collapsed in 0.4.3.** The suite gained `supports_tools`, `pull` with a bounded line reader and a patient transport; the app keeps its policy wrapper (plain `http`, loopback unless configured, starting the app) and its five policy tests. |
| 2 | `host/connectivity.rs`: a timed report — every adapter's addresses, MTU, counters, the resolver answer and three timed TCP probes | `vn_net::connectivity`: `dns_resolves`, `tcp_reachable`, and a `Reachability` of two booleans | **Kept.** The page asks "what does the network look like", not "is this host up": the adapter inventory comes from `vn-sys`, and the two facts would lose their timings and address lists. The duplicated code is one `to_socket_addrs` and one `connect_timeout`, not a client. |
| 3 | `host/github.rs`: list a public account or organisation, paginate it, clone or pull each repository | `vn_net::github`: releases, assets, and `Repo` as `owner/name`; built on `ureq` | **Kept.** The app's request goes through the public-address/redirect policy in `host/media.rs`; `vn_net::github` would replace that with `ureq`'s own redirect handling for the one API endpoint that can redirect. The shared part is the `Repo` shape and JSON parsing, which is small. |
| 4 | `vnp_core::state`: `Load<T>`, `SysFacts`, chat, library, downloads | `vn_core::load::Load<T>` is a *settings file* (Missing/Loaded/Invalid); the job and notice vocabulary is already re-exported by `state.rs` | **Not a duplication.** One is a request state (Unknown/Loading/Ready/Failed) and the other is a file's provenance; merging them would be a wrong abstraction. The genuinely shared types were already re-exported, not copied. |

The lesson, now written down: a suite crate and an application can both own "an HTTP client"
and mean different things by it. The one that was a duplicate was the one with the same
guarantees; the two that were not are the ones whose transport is part of the feature.

## What the application looks like now

- `vnp-host::docproc` is I/O only: resolve, read, decode, write atomically, and hand
  `vn_doc::convert::Part` values to the engine.
- `vnp-host::media` is the transport the `Fetch` seam asks for: one TLS stack, one address
  policy, one bounded body.
- `vnp-ui::preview` builds the specimen book and paints it through `vn_ui::document`.
- `vnp-core::peripherals` is gone; the page and the worker name `vn_sys::devices`.
- `vn-net` is a dependency again, for the port scan, and its client uses the same provider
  as the rest of the tree.

## Problems and half done things

1. **The probe has no page yet.** `vnp_media::probe` and `vnp_host::media::probe` exist and
   are tested; [`TRANSFERS.md`](TRANSFERS.md) designs the card, and the `Action`, the worker
   case and the `World` field are still to be written.
2. **The Transferências page has its first pass.** The inspector, the variant pick, the
   destination card, the refusal card and the origin column are in; the mockup's denser
   two-column arrangement and its empty-state copy are still to refine.
3. **07 hyphenation is untouched.** Two tiers designed in
   `mockups/processar-restantes.html`: a manual soft hyphen (no data, shippable now) and
   automatic hyphenation (a pattern table per language — the one item that ships data).
4. **The preview and the PDF measure with two shapers** — egui's fonts against `harfrust`
   over the same bytes. The painter now reads the same faces the writer embeds; the last
   drift is in the shaping stack, not the files.
5. **`assets/screenshots/processar.png` is from 0.1.5** — the page has gained four alignment
   chips, three spacing sliders, two furniture switches and a real preview since.
6. **`vnp-core::state` mixes two kinds of thing** — the application's state and the suite's
   generic vocabulary. See duplication 4.
7. **The design board still marks 05 and 06 as "a seguir".** Both shipped: 05 here, 06 as
   `vn-ui`'s measurement and painter. The sheet records the decision, not the state.
8. **The local suite gate needs `TMP`/`TEMP` inside the workspace** on Windows under this
   sandbox, or `link.exe` fails with `LNK1104`. An environment quirk, not a repository
   problem. The media tests write their temporary folders under `target/tmp` for the same
   reason.
9. **`v0.3.8` never existed as a release.** This repository's log still has a commit titled
   "the suite is v0.3.8" — history, not a claim about what shipped.
