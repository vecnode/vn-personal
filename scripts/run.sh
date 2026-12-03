#!/usr/bin/env bash
# vn-personal - build the release window and open it.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "Cargo was not found on PATH. Install Rust 1.95 or newer: https://rustup.rs/" >&2
  exit 1
fi

echo "Building vn-personal for release..."
cargo build --release -p vn-personal

echo "Opening the window. Close it to quit."
exec ./target/release/vn-personal "$@"
