import init, { apply_action as coreApply, new_game as coreNewGame } from './pkg/horsey_wasm';

let initialized: Promise<void> | null = null;

async function ensureInit() {
  if (!initialized) {
    initialized = init().then(() => {});
  }
  return initialized;
}

export async function newGame() {
  await ensureInit();
  return coreNewGame();
}

export async function applyAction(state: unknown, action: unknown) {
  await ensureInit();
  return coreApply(state as any, action as any);
}
