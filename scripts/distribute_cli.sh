#!/usr/bin/env bash
# Package vn-personal and vn into a folder on the Desktop.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "[ERROR] cargo not found in PATH." >&2
  exit 1
fi

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
DIST="${HOME}/Desktop/vn-personal-${VERSION}"

echo "[INFO] Building vn-personal and vn (release)..."
cargo build --release -p vn-personal -p vn

rm -rf "$DIST"
mkdir -p "$DIST"

cp target/release/vn-personal target/release/vn "$DIST"/
cp README.md LICENSE NOTICE THIRD-PARTY-NOTICES.md "$DIST"/
cp -R docs scripts docker dotfiles "$DIST"/

echo
echo "Distribution ready: $DIST"
echo "Run: $DIST/vn-personal"
echo "CLI: $DIST/vn --help"
