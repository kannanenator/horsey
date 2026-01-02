import init, {
  ai_choose_action as coreAiChoose,
  apply_action as coreApply,
  legal_actions as coreLegal,
  new_game as coreNewGame,
  state_hash as coreHash
} from './pkg/horsey_wasm';

let initialized: Promise<void> | null = null;

async function ensureInit() {
  if (!initialized) {
    initialized = init().then(() => {});
  }
  return initialized;
}

export async function newGame(
  numPlayers: number,
  seed: number,
  trackLen: number,
  horseCount: number
) {
  await ensureInit();
  return coreNewGame(numPlayers, BigInt(seed), trackLen, horseCount);
}

export async function legalActions(state: unknown, player: number) {
  await ensureInit();
  return coreLegal(state as any, player);
}

export async function applyAction(state: unknown, player: number, action: unknown) {
  await ensureInit();
  return coreApply(state as any, player, action as any);
}

export async function stateHash(state: unknown) {
  await ensureInit();
  return coreHash(state as any);
}

export async function aiChooseAction(
  state: unknown,
  player: number,
  difficulty: string,
  aiSeed: number
) {
  await ensureInit();
  return coreAiChoose(state as any, player, difficulty, BigInt(aiSeed));
}
