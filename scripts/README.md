# scripts

The launchers and the OS task scripts.

## Launchers

| File | Does |
|---|---|
| `run.bat` / `run.sh` | build the release window (`-p vn-personal`) and open it |
| `run_cli.bat` / `run_cli.sh` | build the CLI (`-p vn`), install RustScan if it is missing, and run it |
| `distribute_cli.bat` / `distribute_cli.sh` | package `vn-personal`, `vn`, the docs, the scripts and the licences into one folder |

## Task scripts

`win11/` and `ubuntu22/` hold the matched `.bat`/`.sh` pairs the Tarefas page runs. `vn run
<name>` resolves a fixed name in `crates/core/src/scripts.rs` to one of these files; no path
comes from the window.

| Folder | Host |
|---|---|
| `win11/` | Windows 11 |
| `ubuntu22/` | Ubuntu 22.04 |

Dependencies: curl, git, jq and rustscan (`cargo install rustscan`, which the CLI
launcher does once). There is no Docker, `yt-dlp` or ffmpeg to install.
