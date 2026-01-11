<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { aiChooseAction, applyAction, legalActions, newGame } from './lib/wasm';

  type TileEffect = 'oasis_plus_one' | 'mirage_minus_one';
  type FinalBetKind = 'winner' | 'loser';
  type Difficulty = 'Easy' | 'Medium' | 'Hard';

  type Action =
    | { type: 'roll' }
    | { type: 'place_tile'; at: number; effect: TileEffect }
    | { type: 'take_leg_bet'; horse: number }
    | { type: 'take_final_bet'; kind: FinalBetKind; horse: number };

  type Tile = { owner: number; effect: TileEffect };
  type Space = { stack: number[]; tile?: Tile | null };
  type PlayerState = { coins: number; leg_bets: any[]; final_bets: any[] };
  type GameState = {
    phase: any;
    track_len: number;
    normal_horse_count: number;
    horse_count: number;
    horses: number[];
    horse_kinds: string[];
    board: Space[];
    dice: { available: number[]; rng_seed: string };
    players: PlayerState[];
    current_player: number;
    leg: { leg_bet_supply: any; rolled_count: number };
    events: any[];
  };

  type NormalizedEvent = { type: string; [key: string]: any };

  let localState: GameState | null = null;
  let localLegal: Action[] = [];
  let localStatus = '';

  let numPlayers = 2;
  let aiPlayers = 1;
  let difficulty: Difficulty = 'Medium';
  let seed = 123;
  let localTrackLen = 16;
  let localHorseCount = 5;
  let animationSpeed: 'Slow' | 'Normal' | 'Fast' = 'Normal';
  let skipAnimations = false;

  let eventsQueue: NormalizedEvent[] = [];
  let activeEvent: NormalizedEvent | null = null;
  let eventHistory: NormalizedEvent[] = [];
  let animating = false;
  let aiRunning = false;
  let aiStep = 0;

  let coinToasts: { id: number; player: number; message: string }[] = [];
  let toastId = 0;

  let banner: { title: string; subtitle?: string } | null = null;

  let selectedTile = '';
  let selectedLegBet: number | null = null;
  let selectedFinalBet = '';

  let highlightedHorse: number | null = null;
  let highlightedSpaces: number[] = [];
  let tileFlash: number | null = null;

  $: if (aiPlayers > numPlayers - 1) aiPlayers = Math.max(0, numPlayers - 1);
  $: if (aiPlayers < 0) aiPlayers = 0;
  $: if (skipAnimations) {
    eventsQueue = [];
    activeEvent = null;
  }

  const horseColors = ['#fb7185', '#f59e0b', '#22c55e', '#0ea5e9', '#a855f7', '#f97316', '#14b8a6', '#64748b'];
  let laneInset = 70;
  let laneDash = 35;
  let laneNotch = 32;
  let trackRadiusX = 230;
  let trackRadiusY = 140;
  let trackEl: HTMLDivElement | null = null;

  function isGameOver(state: GameState | null) {
    if (!state) return false;
    if (typeof state.phase === 'string') return state.phase === 'game_over';
    return Boolean(state.phase?.game_over);
  }

  function isAiPlayer(id: number) {
    return id > 0 && id <= aiPlayers;
  }

  function horseKind(state: GameState | null, id: number) {
    return state?.horse_kinds?.[id] ?? 'normal';
  }

  function horseLabel(id: number) {
    const kind = horseKind(localState, id);
    if (kind === 'reverse_black') return 'Black horse';
    if (kind === 'reverse_white') return 'White horse';
    return `Horse ${id + 1}`;
  }

  function horseStyle(id: number) {
    const kind = horseKind(localState, id);
    if (kind === 'reverse_black') {
      return '--chip:#0f172a;--chip-text:#f8fafc;--chip-border:#0f172a;';
    }
    if (kind === 'reverse_white') {
      return '--chip:#f8fafc;--chip-text:#0f172a;--chip-border:#0f172a;';
    }
    return `--chip:${horseColors[id % horseColors.length]};--chip-text:#1b1b1f;--chip-border:transparent;`;
  }

  function horseEmoji(id: number) {
    const kind = horseKind(localState, id);
    if (kind === 'reverse_white') return '🐴';
    return '🐎';
  }

  function formatBoard(state: GameState) {
    return state.board
      .map((space, idx) => {
        const stack = space.stack.length ? space.stack.map((c) => horseLabel(c)).join(' / ') : '-';
        const tile = space.tile ? ` [${space.tile.effect} by P${space.tile.owner + 1}]` : '';
        return `${idx}: ${stack}${tile}`;
      })
      .filter((row) => row.includes('/') || row.includes('Horse') || row.includes('['))
      .join('\n');
  }

  function normalizeEvent(evt: any): NormalizedEvent | null {
    if (!evt) return null;
    if (evt.type) return evt as NormalizedEvent;
    const keys = Object.keys(evt);
    if (keys.length === 0) return null;
    const key = keys[0];
    const payload = evt[key] ?? {};
    return { type: toSnake(key), ...payload };
  }

  function toSnake(name: string) {
    return name
      .replace(/([a-z])([A-Z])/g, '$1_$2')
      .replace(/\s+/g, '_')
      .toLowerCase();
  }

  function eventLabel(evt: NormalizedEvent) {
    switch (evt.type) {
      case 'die_drawn':
        return `P${evt.player + 1} rolled ${horseLabel(evt.horse)} (${evt.value})`;
      case 'horse_moved':
        return `${horseLabel(evt.horse)} moved ${evt.from}→${evt.to}`;
      case 'tile_placed':
        return `P${evt.player + 1} placed ${evt.effect === 'oasis_plus_one' ? '+1' : '-1'} tile at ${evt.at}`;
      case 'leg_bet_taken':
        return `P${evt.player + 1} took leg bet on ${horseLabel(evt.horse)} (${evt.payout})`;
      case 'final_bet_taken':
        return `P${evt.player + 1} took ${evt.kind} bet on ${horseLabel(evt.horse)}`;
      case 'tile_triggered':
        return `Tile at ${evt.at} (${evt.effect})`;
      case 'coin_change': {
        const delta = evt.delta;
        return `P${evt.player + 1} ${delta > 0 ? '+' : ''}${delta} (${evt.reason})`;
      }
      case 'leg_ended':
        return `Leg ended: ${evt.standings?.map((c: number) => horseLabel(c)).join(', ')}`;
      case 'game_ended':
        return 'Game ended';
      default:
        return JSON.stringify(evt);
    }
  }

  function generateRandomSeed() {
    seed = Math.floor(Math.random() * 1_000_000_000);
  }

  function parseTileEffect(effect: string): TileEffect {
    return effect === 'mirage_minus_one' ? 'mirage_minus_one' : 'oasis_plus_one';
  }

  function parseFinalBetKind(kind: string): FinalBetKind {
    return kind === 'loser' ? 'loser' : 'winner';
  }

  async function startLocalGame() {
    try {
      localState = (await newGame(numPlayers, seed, localTrackLen, localHorseCount)) as GameState;
      localStatus = 'Local game started';
      eventsQueue = [];
      activeEvent = null;
      eventHistory = [];
      banner = null;
      aiStep = 0;
      await refreshLocalLegal();
      await maybeRunAiTurns();
    } catch (err) {
      localStatus = `Error starting game: ${err}`;
    }
  }

  async function refreshLocalLegal() {
    if (!localState) return;
    try {
      localLegal = (await legalActions(localState, localState.current_player)) as Action[];
    } catch (err) {
      localLegal = [];
      localStatus = `Failed to load legal actions: ${err}`;
    }
  }

  function legalRoll() {
    if (!localState) return false;
    if (localLegal.length === 0) {
      return localState.dice.available.length > 0;
    }
    return localLegal.some((a) => a.type === 'roll');
  }

  function legalTileOptions() {
    return localLegal.filter((a) => a.type === 'place_tile') as Array<
      { type: 'place_tile'; at: number; effect: TileEffect }
    >;
  }

  function legalLegBetOptions() {
    return localLegal
      .filter((a) => a.type === 'take_leg_bet')
      .map((a) => (a as { type: 'take_leg_bet'; horse: number }).horse);
  }

  function legalFinalBetOptions() {
    return localLegal.filter((a) => a.type === 'take_final_bet') as Array<
      { type: 'take_final_bet'; kind: FinalBetKind; horse: number }
    >;
  }

  function actionDisabled() {
    return animating || aiRunning || (localState && isAiPlayer(localState.current_player));
  }

  async function runLocalAction(action: Action) {
    if (!localState) return;
    try {
      const next = (await applyAction(localState, localState.current_player, action)) as GameState;
      applyStateUpdate(next);
      localStatus = `Action ${action.type} applied`;
    } catch (err) {
      localStatus = `Action failed: ${err}`;
    } finally {
      await refreshLocalLegal();
      await maybeRunAiTurns();
    }
  }

  function applyStateUpdate(next: GameState) {
    localState = next;
    const normalized = (next.events ?? []).map(normalizeEvent).filter(Boolean) as NormalizedEvent[];
    eventsQueue = [...eventsQueue, ...normalized];
    eventHistory = [...eventHistory, ...normalized];
    if (skipAnimations) {
      eventsQueue = [];
      activeEvent = null;
    } else {
      void processEventQueue();
    }
  }

  async function processEventQueue() {
    if (animating || skipAnimations) return;
    animating = true;
    while (eventsQueue.length > 0 && !skipAnimations) {
      const evt = eventsQueue.shift() as NormalizedEvent;
      activeEvent = evt;
      applyHighlights(evt);
      if (evt.type === 'coin_change') {
        pushToast(evt.player, `${evt.delta > 0 ? '+' : ''}${evt.delta}`);
      }
      if (evt.type === 'leg_ended') {
        banner = { title: 'Leg complete', subtitle: 'Bets resolved' };
        setTimeout(() => {
          banner = null;
        }, animationDelay());
      }
      if (evt.type === 'game_ended') {
        banner = null;
      }
      await wait(animationDelay());
      clearHighlights();
      if (evt.type === 'leg_ended') {
        banner = null;
      }
    }
    activeEvent = null;
    animating = false;
  }

  function applyHighlights(evt: NormalizedEvent) {
    highlightedHorse = null;
    highlightedSpaces = [];
    tileFlash = null;
    if (evt.type === 'die_drawn') {
      highlightedHorse = evt.horse;
    }
    if (evt.type === 'horse_moved') {
      highlightedHorse = evt.horse;
      highlightedSpaces = [evt.from, evt.to];
    }
    if (evt.type === 'tile_triggered') {
      tileFlash = evt.at;
    }
  }

  function clearHighlights() {
    highlightedHorse = null;
    highlightedSpaces = [];
    tileFlash = null;
  }

  function animationDelay() {
    switch (animationSpeed) {
      case 'Slow':
        return 850;
      case 'Fast':
        return 220;
      default:
        return 450;
    }
  }

  function wait(ms: number) {
    return new Promise((resolve) => setTimeout(resolve, ms));
  }

  function pushToast(player: number, message: string) {
    const id = toastId++;
    coinToasts = [...coinToasts, { id, player, message }];
    setTimeout(() => {
      coinToasts = coinToasts.filter((t) => t.id !== id);
    }, 1200);
  }

  async function maybeRunAiTurns() {
    if (!localState || isGameOver(localState)) return;
    if (!isAiPlayer(localState.current_player)) return;

    aiRunning = true;
    let steps = 0;
    while (localState && isAiPlayer(localState.current_player) && !isGameOver(localState)) {
      if (steps > 20) break;
      const action = (await aiChooseAction(
        localState,
        localState.current_player,
        difficulty,
        seed + aiStep
      )) as Action;
      aiStep += 1;
      const next = (await applyAction(localState, localState.current_player, action)) as GameState;
      applyStateUpdate(next);
      await refreshLocalLegal();
      if (!skipAnimations) {
        await processEventQueue();
      }
      steps += 1;
      await tick();
      await wait(0);
    }
    aiRunning = false;
  }

  function normalHorseIds(state: GameState) {
    return state.horses.filter((horse) => horse < state.normal_horse_count);
  }

  function legBetSupplyEntries(state: GameState) {
    return normalHorseIds(state).map((horse) => ({
      horse,
      payouts: getLegBetSupply(state, horse)
    }));
  }

  function getLegBetSupply(state: GameState, horse: number): number[] {
    const supply = state.leg.leg_bet_supply;
    if (!supply) return [];
    if (supply instanceof Map) {
      return supply.get(horse) || supply.get(String(horse)) || [];
    }
    return supply[horse] || supply[String(horse)] || [];
  }

  function finalBetsForPlayer(state: GameState, player: number) {
    return state.players[player].final_bets || [];
  }

  function spaceStyle(index: number, total: number) {
    const angle = (index / total) * Math.PI * 2 - Math.PI / 2;
    const x = Math.cos(angle) * trackRadiusX;
    const y = Math.sin(angle) * trackRadiusY;
    const rot = angle + Math.PI / 2;
    return `--slot-rot:${rot}rad; transform: translate(-50%, -50%) translate(${x}px, ${y}px) rotate(var(--slot-rot));`;
  }

  onMount(() => {
    if (!trackEl) return;
    const update = () => {
      const rect = trackEl?.getBoundingClientRect();
      if (!rect) return;
      const laneWidth = rect.height * 0.4;
      laneInset = Math.min(laneWidth, rect.height * 0.45);
      laneDash = laneInset * 0.65;
      laneNotch = Math.max(22, laneInset * 0.7);
      const midOffset = laneInset / 2;
      trackRadiusX = rect.width / 2 - midOffset;
      trackRadiusY = rect.height / 2 - midOffset;
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(trackEl);
    return () => observer.disconnect();
  });

  function endLocalGame() {
    if (!localState) return;
    const standings = localState.players.map((p, idx) => [idx, p.coins]);
    localState = {
      ...localState,
      phase: { game_over: { standings } }
    };
    banner = { title: 'Game over', subtitle: 'Ended manually' };
    localStatus = 'Game ended manually';
  }

  function gameStandings(state: GameState | null) {
    if (!state || typeof state.phase === 'string') return [];
    return state.phase?.game_over?.standings ?? [];
  }
</script>

<main class="layout">
  <header class="hero">
    <div>
      <p class="overline">Horsey</p>
      <h1>Solo strategy, animated.</h1>
      <p class="subtitle">Play against bots with deterministic rolls and snappy event playback.</p>
    </div>
    <div class="hero-card">
      <h3>Solo setup</h3>
      <p>Choose players, bots, and seed before you start.</p>
      <div class="hero-meta">
        <span>Seed: {seed}</span>
        <span>Track: {localTrackLen}</span>
        <span>Normal horses: {localHorseCount}</span>
      </div>
    </div>
  </header>

  <section class="panel">
    <div class="panel-header">
      <div>
        <h2>Solo game</h2>
        <p class="status">{localStatus}</p>
      </div>
      {#if localState && !isGameOver(localState)}
        <button class="ghost" on:click={endLocalGame}>End game</button>
      {/if}
    </div>

    {#if !localState || isGameOver(localState)}
      <div class="settings-grid">
        <label>
          Players
          <input type="number" min="2" max="8" bind:value={numPlayers} />
        </label>
        <label>
          AI players
          <input type="number" min="0" max={numPlayers - 1} bind:value={aiPlayers} />
        </label>
        <label>
          Difficulty
          <select bind:value={difficulty}>
            <option value="Easy">Easy</option>
            <option value="Medium">Medium</option>
            <option value="Hard">Hard</option>
          </select>
        </label>
        <label>
          Seed
          <div class="inline-input">
            <input type="number" bind:value={seed} />
            <button class="ghost" on:click={generateRandomSeed}>Random</button>
          </div>
        </label>
        <label>
          Track length
          <input type="number" min="8" max="30" bind:value={localTrackLen} />
        </label>
        <label>
          Normal horses
          <input type="number" min="2" max="8" bind:value={localHorseCount} />
        </label>
        <label>
          Animation speed
          <select bind:value={animationSpeed}>
            <option value="Slow">Slow</option>
            <option value="Normal">Normal</option>
            <option value="Fast">Fast</option>
          </select>
        </label>
        <label class="toggle">
          <input type="checkbox" bind:checked={skipAnimations} />
          Skip animations
        </label>
        <div class="settings-action">
          <button on:click={startLocalGame}>Start new game</button>
        </div>
      </div>
    {/if}

    {#if localState}
      <div class="hud">
        <div class="hud-card">
          <p class="label">Current turn</p>
          <h3>P{localState.current_player + 1}</h3>
          <p class="sub">{isAiPlayer(localState.current_player) ? 'AI bot' : 'Human player'}</p>
        </div>
        <div class="hud-card">
          <p class="label">Dice remaining</p>
          <h3>{localState.dice.available.length}</h3>
          <p class="sub">Leg {localState.leg.rolled_count + 1}</p>
        </div>
        <div class="hud-card">
          <p class="label">Track</p>
          <h3>{localState.track_len}</h3>
          <p class="sub">
            Normal {localState.normal_horse_count} + reverse {localState.horse_count - localState.normal_horse_count}
          </p>
        </div>
        <div class="hud-card">
          <p class="label">Players</p>
          <div class="coins">
            {#each localState.players as player, idx}
              <div class="coin">
                <span>P{idx + 1}</span>
                <strong>{player.coins}</strong>
                {#if isAiPlayer(idx)}
                  <small>AI</small>
                {:else}
                  <small>Human</small>
                {/if}
                {#each coinToasts.filter((t) => t.player === idx) as toast}
                  <span class="toast">{toast.message}</span>
                {/each}
              </div>
            {/each}
          </div>
        </div>
      </div>

      <div class="track-wrap">
        <div
          class="track"
          bind:this={trackEl}
          style={`--lane-inner:${laneInset}px; --lane-dash:${laneDash}px; --lane-notch:${laneNotch}px;`}
        >
          {#each localState.board as space, idx}
            <div
              class={`track-space ${highlightedSpaces.includes(idx) ? 'space--active' : ''} ${
                tileFlash === idx ? 'space--flash' : ''
              }`}
              style={spaceStyle(idx, localState.track_len + 1)}
            >
              <div class="slot-line"></div>
              <div class="slot-content">
                <div class="space-index">{idx}</div>
                {#if space.tile}
                  <div class={`tile ${space.tile.effect === 'oasis_plus_one' ? 'tile--plus' : 'tile--minus'}`}>
                    {space.tile.effect === 'oasis_plus_one' ? '+1' : '-1'}
                    <span>P{space.tile.owner + 1}</span>
                  </div>
                {/if}
                <div class="stack">
                  {#each space.stack as horse}
                    <span
                      class={`chip ${highlightedHorse === horse ? 'chip--active' : ''}`}
                      style={horseStyle(horse)}
                    >
                      <span class="horse-emoji">{horseEmoji(horse)}</span>
                    </span>
                  {/each}
                </div>
              </div>
            </div>
          {/each}
          <div class="track-center">
            <h3>Horsey Track</h3>
            <p>{localState.track_len + 1} spaces</p>
          </div>
        </div>
      </div>

      <div class="below-track">
        <div class="action-panel">
          <h3>Actions</h3>
          <button disabled={!legalRoll() || actionDisabled()} on:click={() => runLocalAction({ type: 'roll' })}>
            Roll
          </button>

          {#if localState}
            <div class="action-block">
              <label for="place-tile-select">Place tile</label>
              <select id="place-tile-select" bind:value={selectedTile}>
                <option value="" disabled>Choose space</option>
                {#each localState.board as space, idx}
                  {#if idx > 0 && idx < localState.track_len}
                    <option value={`${idx}|oasis_plus_one`}>Space {idx} (+1)</option>
                    <option value={`${idx}|mirage_minus_one`}>Space {idx} (-1)</option>
                  {/if}
                {/each}
              </select>
              <button
                disabled={!selectedTile || actionDisabled()}
                on:click={() => {
                  if (!selectedTile) return;
                  const [at, effect] = selectedTile.split('|');
                  runLocalAction({ type: 'place_tile', at: Number(at), effect: parseTileEffect(effect) });
                  selectedTile = '';
                }}
              >
                Place tile
              </button>
            </div>

            <div class="action-block">
              <label for="leg-bet-select">Take leg bet</label>
              <select id="leg-bet-select" bind:value={selectedLegBet}>
                <option value="" disabled>Choose horse</option>
                {#each normalHorseIds(localState) as horse}
                  <option value={horse}>{horseLabel(horse)}</option>
                {/each}
              </select>
              <button
                disabled={selectedLegBet === null || actionDisabled()}
                on:click={() => {
                  if (selectedLegBet === null) return;
                  runLocalAction({ type: 'take_leg_bet', horse: Number(selectedLegBet) });
                  selectedLegBet = null;
                }}
              >
                Take leg bet
              </button>
            </div>

            <div class="action-block">
              <label for="final-bet-select">Final bet</label>
              <select id="final-bet-select" bind:value={selectedFinalBet}>
                <option value="" disabled>Choose bet</option>
                <optgroup label="Winner">
                  {#each normalHorseIds(localState) as horse}
                    <option value={`winner|${horse}`}>Winner – {horseLabel(horse)}</option>
                  {/each}
                </optgroup>
                <optgroup label="Loser">
                  {#each normalHorseIds(localState) as horse}
                    <option value={`loser|${horse}`}>Loser – {horseLabel(horse)}</option>
                  {/each}
                </optgroup>
              </select>
              <button
                disabled={!selectedFinalBet || actionDisabled()}
                on:click={() => {
                  if (!selectedFinalBet) return;
                  const [kind, horse] = selectedFinalBet.split('|');
                  runLocalAction({
                    type: 'take_final_bet',
                    kind: parseFinalBetKind(kind),
                    horse: Number(horse)
                  });
                  selectedFinalBet = '';
                }}
              >
                Take final bet
              </button>
            </div>
          {/if}
        </div>

        <div class="bets-panel">
          <h3>Leg bets</h3>
          {#each legBetSupplyEntries(localState) as entry}
            <div class="bet-row">
              <span>{horseLabel(entry.horse)}</span>
              <div class="payouts">
                {#each entry.payouts as payout}
                  <span>{payout}</span>
                {/each}
                {#if entry.payouts.length === 0}
                  <span class="empty">empty</span>
                {/if}
              </div>
            </div>
          {/each}
        </div>

        <div class="bets-panel">
          <h3>Final bets</h3>
          {#each localState.players as player, idx}
            <div class="bet-row">
              <span>P{idx + 1}</span>
              <div class="payouts">
                {#each finalBetsForPlayer(localState, idx) as bet}
                  <span>{bet.kind} H{bet.horse + 1}</span>
                {/each}
                {#if finalBetsForPlayer(localState, idx).length === 0}
                  <span class="empty">none</span>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </div>

      <div class="event-log log-panel">
        <h4>Full game log</h4>
        <ul>
          {#each eventHistory as evt}
            <li>{eventLabel(evt)}</li>
          {/each}
        </ul>
        {#if eventHistory.length === 0}
          <p class="status">No events yet.</p>
        {/if}
        {#if activeEvent}
          <div class="event-now">Now: {eventLabel(activeEvent)}</div>
        {/if}
      </div>

      {#if isGameOver(localState)}
        <div class="panel muted" style="margin-top: 1.5rem;">
          <div class="panel-header">
            <h3>Final standings</h3>
            <button on:click={startLocalGame}>New game</button>
          </div>
          <div class="coins">
            {#each gameStandings(localState) as entry}
              <div class="coin">
                <span>P{entry[0] + 1}</span>
                <strong>{entry[1]}</strong>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {/if}
  </section>

  <section class="panel muted">
    <div class="panel-header">
      <h2>Multiplayer</h2>
      <p class="status">Not updated in this milestone.</p>
    </div>
    <p>Multiplayer UI remains basic and will be revisited later.</p>
  </section>

  {#if banner && !(localState && isGameOver(localState))}
    <div class="banner">
      <div>
        <h3>{banner.title}</h3>
        {#if banner.subtitle}
          <p>{banner.subtitle}</p>
        {/if}
        {#if localState && isGameOver(localState)}
          <button on:click={startLocalGame}>New game</button>
        {/if}
      </div>
    </div>
  {/if}

  {#if localState}
    <details class="debug">
      <summary>Debug state</summary>
      <pre>{formatBoard(localState)}</pre>
    </details>
  {/if}
</main>
