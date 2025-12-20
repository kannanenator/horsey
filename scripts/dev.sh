#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "wasm-pack is required. Install from https://rustwasm.github.io/wasm-pack/installer/"
  exit 1
fi

"$ROOT_DIR/scripts/build_wasm.sh"

pushd "$ROOT_DIR" >/dev/null
cargo run -p horsey_server &
SERVER_PID=$!
popd >/dev/null

pushd "$ROOT_DIR/web" >/dev/null
if [ ! -d node_modules ]; then
  npm install
fi
npm run dev -- --host --port 5173 &
WEB_PID=$!
popd >/dev/null

trap 'kill $SERVER_PID $WEB_PID 2>/dev/null' EXIT
wait
