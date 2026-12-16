#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT_DIR/target/release/trine"

if [[ ! -x "$BIN" ]]; then
  echo "[Trine] Building release binaries (first run only)..."
  export PATH="$HOME/.cargo/bin:$PATH"
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo not found. Install Rust via https://rustup.rs/ or download a prebuilt binary from GitHub Releases." >&2
    exit 1
  fi
  (cd "$ROOT_DIR" && cargo build --workspace --release --locked)
fi

exec "$BIN" "$@"
