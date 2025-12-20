#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="$ROOT_DIR/web/src/lib/wasm/pkg"

echo "Building wasm package into $OUT_DIR"
wasm-pack build --target web --out-dir "$OUT_DIR" --out-name horsey_wasm "$ROOT_DIR/crates/horsey_wasm"
