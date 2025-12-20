# Horsey

Bet on a wacky horse race. Inspired by [Camel Up](https://boardgamegeek.com/boardgame/153938/camel-up).

## Monorepo layout

- `crates/horsey_core`: deterministic game engine
- `crates/horsey_protocol`: serde message types for websocket client/server
- `crates/horsey_wasm`: wasm-bindgen wrapper around `horsey_core`
- `crates/horsey_server`: axum websocket server with in-memory rooms
- `crates/horsey_ai`: placeholder for future AI work
- `web/`: Vite + Svelte + TS frontend (loads wasm from `src/lib/wasm/pkg/`)
- `scripts/`: helper scripts (`build_wasm.sh`, `dev.sh`)

## Quickstart

Prereqs: Rust 1.92+, `wasm-pack`, Node 18+.

```bash
# build wasm bundle for the web app
scripts/build_wasm.sh

# run server + web dev server
scripts/dev.sh
```

The server listens on `http://localhost:3001` (`/ws` for websockets). The web app dev server defaults to `http://localhost:5173`.
