# Horsey

Bet on a wacky horse race. Inspired by [Camel Up](https://boardgamegeek.com/boardgame/153938/camel-up).

## Monorepo layout

- `crates/horsey_core`: deterministic Camel Up–like rules engine
- `crates/horsey_protocol`: serde message types for websocket client/server
- `crates/horsey_wasm`: wasm-bindgen wrapper around `horsey_core`
- `crates/horsey_server`: axum websocket server with in-memory rooms + turn validation
- `crates/horsey_ai`: placeholder for future AI work
- `web/`: Vite + Svelte + TS frontend (loads wasm from `src/lib/wasm/pkg/`)
- `scripts/`: helper scripts (`build_wasm.sh`, `dev.sh`)

## Quickstart

Prereqs: Rust 1.92+, `wasm-pack`, Node 18+.

```bash
# build wasm bundle for the web app
scripts/build_wasm.sh

# run server + web dev server (WS on 3001, web on 5173)
scripts/dev.sh
```

The server listens on `http://localhost:3001` (`/ws` for websockets). The web app dev server defaults to `http://localhost:5173`.

## Playing (Milestone 2)

The engine now supports a minimal, deterministic Horsey game loop:
- Actions: roll, place tile (+1/-1, not adjacent), take leg bet, take final bet (winner/loser). Legs end automatically when all dice are rolled.
- Events are stored per action for UI animation/logging.
- Legs score after all dice rolled; game ends when a horse crosses the track length.
- Track length and number of horses are configurable at game start.

### Solo (local WASM)
1. Open `http://localhost:5173`.
2. Choose player count, seed, track length, and number of horses, then start a local game.
3. Use the action buttons that are currently legal (via WASM `legal_actions`).

### Multiplayer (WS, server authoritative)
1. Create a room (choose player count, seed, track length, and number of horses) or join with a room code.
2. Send actions over WebSocket; server validates turn order and legality using the shared core.
3. Events and state updates broadcast to all players.

## Development

- `cargo test` – runs core + workspace tests.
- `scripts/build_wasm.sh` – rebuilds the WASM package used by the web UI.
- `scripts/dev.sh` – starts the Axum server and Vite dev server together.
