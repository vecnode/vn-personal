#!/usr/bin/env bash
# vn-personal - build and run the CLI.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "[ERROR] cargo not found in PATH."
  echo "Install Rust 1.95 or newer: https://rustup.rs/"
  exit 1
fi

echo "[INFO] Building vn..."
cargo build -p vn

if ! command -v rustscan >/dev/null 2>&1; then
  echo "[INFO] rustscan not found. Installing via cargo (one-time)..."
  if ! cargo install rustscan; then
    echo "[WARNING] rustscan is still missing; 'vn net scan' will not work."
  fi
fi

exec ./target/debug/vn "$@"
