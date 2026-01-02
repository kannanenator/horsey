<script lang="ts">
  import { onMount } from 'svelte';
  import { applyAction, legalActions, newGame } from './lib/wasm';

  type TileEffect = 'oasis_plus_one' | 'mirage_minus_one';
  type FinalBetKind = 'winner' | 'loser';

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
    horse_count: number;
    horses: number[];
    board: Space[];
    dice: { available: number[]; rng_seed: string };
    players: PlayerState[];
    current_player: number;
    leg: { leg_bet_supply: Record<number, number[]>; rolled_count: number };
    events: any[];
  };

  type PlayerInfo = { id: number; name: string };

  let localState: GameState | null = null;
  let localLegal: Action[] = [];
  let numPlayers = 2;
  let seed = 123;
  let tilePos = 3;
  let tileEffect: TileEffect = 'oasis_plus_one';
  let betHorse = 0;
  let finalBetHorse = 0;
  let finalBetKind: FinalBetKind = 'winner';
  let localStatus = '';
  let localTrackLen = 16;
  let localHorseCount = 5;

  let ws: WebSocket | null = null;
  let roomCode = '';
  let roomId = '';
  let myName = 'Player';
  let myPlayerId: number | null = null;
  let serverState: GameState | null = null;
  let serverPlayers: PlayerInfo[] = [];
  let serverEvents: any[] = [];
  let seq = 1;
  let serverStatus = '';
  let createNumPlayers = 2;
  let createSeed = 999;
  let createTrackLen = 16;
  let createHorseCount = 5;

  const serverUrl = 'ws://localhost:3001/ws';

  onMount(() => {});

  async function startLocalGame() {
    try {
      localState = (await newGame(numPlayers, seed, localTrackLen, localHorseCount)) as GameState;
      localStatus = 'Local game started';
      await refreshLocalLegal();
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

  function hasLegal(type: Action['type']) {
    if (localLegal.length === 0) {
      return true;
    }
    return localLegal.some((a) => a.type === type);
  }

  function isGameOver(state: GameState | null) {
    if (!state) return false;
    if (typeof state.phase === 'string') {
      return state.phase === 'game_over';
    }
    return Boolean(state.phase?.game_over);
  }

  async function runLocalAction(action: Action) {
    if (!localState) return;
    try {
      localState = (await applyAction(localState, localState.current_player, action)) as GameState;
      localStatus = `Action ${action.type} applied`;
    } catch (err) {
      localStatus = `Action failed: ${err}`;
    } finally {
      await refreshLocalLegal();
    }
  }

  function endLocalGame() {
    if (!localState) return;
    const standings = localState.players.map((p, idx) => [idx, p.coins]);
    localState = {
      ...localState,
      phase: { game_over: { standings } }
    };
    localStatus = 'Game ended manually';
    localLegal = [];
  }

  function horseLabel(id: number) {
    return `Horse ${id + 1}`;
  }

  function eventLabel(event: any) {
    if (!event) return '';
    if (event.HorseMoved) {
      return `${horseLabel(event.HorseMoved.horse)} moved ${event.HorseMoved.from}→${event.HorseMoved.to}`;
    }
    if (event.DieDrawn) {
      return `Die: ${horseLabel(event.DieDrawn.horse)} rolled ${event.DieDrawn.value}`;
    }
    if (event.TileTriggered) {
      return `Tile at ${event.TileTriggered.at} (${event.TileTriggered.effect})`;
    }
    if (event.CoinChange) {
      const delta = event.CoinChange.delta;
      return `P${event.CoinChange.player + 1} ${delta > 0 ? '+' : ''}${delta} (${event.CoinChange.reason})`;
    }
    if (event.LegEnded) {
      return `Leg ended: ${event.LegEnded.standings?.map((c: number) => horseLabel(c)).join(', ')}`;
    }
    if (event.GameEnded) {
      return `Game ended`;
    }
    switch (event.type) {
      case 'die_drawn':
        return `Die: ${horseLabel(event.horse)} rolled ${event.value}`;
      case 'horse_moved':
        return `${horseLabel(event.horse)} moved ${event.from}→${event.to}`;
      case 'tile_triggered':
        return `Tile at ${event.at} (${event.effect})`;
      case 'coin_change':
        return `P${event.player + 1} ${event.delta > 0 ? '+' : ''}${event.delta} (${event.reason})`;
      case 'leg_ended':
        return `Leg ended: ${event.standings?.map((c: number) => horseLabel(c)).join(', ')}`;
      case 'game_ended':
        return `Game ended`;
      default:
        return JSON.stringify(event);
    }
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

  function ensureSocket(): WebSocket {
    if (ws && ws.readyState === WebSocket.OPEN) return ws;
    ws = new WebSocket(serverUrl);
    ws.onmessage = (evt) => handleServerMessage(evt.data);
    ws.onopen = () => {
      serverStatus = 'Connected';
    };
    ws.onclose = () => {
      serverStatus = 'Disconnected';
    };
    ws.onerror = () => {
      serverStatus = 'WS error';
    };
    return ws;
  }

  function handleServerMessage(raw: string) {
    try {
      const msg = JSON.parse(raw);
      switch (msg.type) {
        case 'room_created':
          roomId = msg.room_id;
          roomCode = msg.room_code;
          serverStatus = `Room created: ${roomCode}`;
          break;
        case 'player_joined':
          serverPlayers = msg.players;
          serverStatus = 'Player joined';
          break;
        case 'room_state':
          roomId = msg.room_id;
          serverState = msg.state;
          serverPlayers = msg.players || serverPlayers;
          serverEvents = msg.state?.events ?? [];
          if (myName) {
            const found = serverPlayers.find((p) => p.name === myName);
            if (found) myPlayerId = found.id;
          }
          serverStatus = 'State synced';
          break;
        case 'action_accepted':
          serverState = msg.state;
          serverEvents = msg.events ?? [];
          serverStatus = `Action seq ${msg.seq} accepted`;
          break;
        case 'action_rejected':
          serverStatus = `Rejected seq ${msg.seq}: ${msg.reason}`;
          break;
      }
    } catch (err) {
      console.error('Failed to parse server message', err);
    }
  }

  function createRoom() {
    const socket = ensureSocket();
    const payload = {
      type: 'create_room',
      num_players: createNumPlayers,
      seed: createSeed,
      track_len: createTrackLen,
      horse_count: createHorseCount
    };
    socket.send(JSON.stringify(payload));
  }

  function joinRoom() {
    const socket = ensureSocket();
    socket.send(JSON.stringify({ type: 'join_room', room_code: roomCode.trim().toUpperCase(), name: myName }));
  }

  async function submitRemoteAction(action: Action) {
    if (!serverState || !roomId || myPlayerId === null) {
      serverStatus = 'Join a room first';
      return;
    }
    const socket = ensureSocket();
    socket.send(JSON.stringify({ type: 'submit_action', room_id: roomId, seq: seq++, action }));
  }

</script>

<main>
  <h1>🐎 Horsey</h1>
      <p class="status">Minimal Camel Up–like engine (WASM + WS)</p>

  <section class="card">
    <div class="section-title">
      <span class="pill">Solo (WASM)</span>
      <span>Deterministic local play</span>
    </div>
    {#if !localState || isGameOver(localState)}
      <div class="row" style="margin-bottom: 0.75rem; align-items: center;">
        <label for="local-players">Players</label>
        <input id="local-players" type="number" min="2" max="8" bind:value={numPlayers} />
        <label for="local-seed">Seed</label>
        <input id="local-seed" type="number" bind:value={seed} />
        <label for="local-track">Track</label>
        <input id="local-track" type="number" min="8" max="30" bind:value={localTrackLen} />
        <label for="local-horses">Horses</label>
        <input id="local-horses" type="number" min="2" max="8" bind:value={localHorseCount} />
        <button on:click={startLocalGame}>Start Local Game</button>
      </div>
    {/if}
    {#if localState}
      <p>
        Phase: {typeof localState.phase === 'string' ? localState.phase : 'game_over'} • Current
        player: P{localState.current_player + 1}
      </p>
      <p>Dice left: {localState.dice.available.length}</p>
      <pre>{formatBoard(localState)}</pre>
      <div class="row">
        <button on:click={() => runLocalAction({ type: 'roll' })} disabled={!hasLegal('roll')}>
          Roll
        </button>
        <button
          on:click={() => runLocalAction({ type: 'place_tile', at: tilePos, effect: tileEffect })}
          disabled={!hasLegal('place_tile')}
        >
          Place Tile
        </button>
        <input type="number" min="1" max={localState.track_len - 1} bind:value={tilePos} />
        <select bind:value={tileEffect}>
          <option value="oasis_plus_one">Oasis (+1)</option>
          <option value="mirage_minus_one">Mirage (-1)</option>
        </select>
      </div>
      <div class="row" style="margin-top: 0.5rem;">
        <button
          on:click={() => runLocalAction({ type: 'take_leg_bet', horse: betHorse })}
          disabled={!hasLegal('take_leg_bet')}
        >
          Take Leg Bet (Horse {betHorse + 1})
        </button>
        <input type="number" min="0" max={localState.horse_count - 1} bind:value={betHorse} />
        <button
          on:click={() =>
            runLocalAction({ type: 'take_final_bet', kind: finalBetKind, horse: finalBetHorse })}
          disabled={!hasLegal('take_final_bet')}
        >
          Final Bet
        </button>
        <select bind:value={finalBetKind}>
          <option value="winner">Winner</option>
          <option value="loser">Loser</option>
        </select>
        <input type="number" min="0" max={localState.horse_count - 1} bind:value={finalBetHorse} />
      </div>
      <div class="row" style="margin-top: 0.75rem;">
        {#each localState.players as p, idx}
          <div class="pill">P{idx + 1}: {p.coins} coins</div>
        {/each}
      </div>
      {#if isGameOver(localState)}
        <div class="log">
          <strong>Final standings:</strong>
          <ul>
            {#each localState.phase.game_over.standings as entry}
              <li>P{entry[0] + 1}: {entry[1]} coins</li>
            {/each}
          </ul>
        </div>
      {/if}
      <div class="log">
        <strong>Events:</strong>
        <ul>
          {#each localState.events as evt}
            <li>{eventLabel(evt)}</li>
          {/each}
        </ul>
      </div>
      {#if !isGameOver(localState)}
        <div style="margin-top: 1rem;">
          <button on:click={endLocalGame}>End Game</button>
        </div>
      {/if}
    {/if}
    <p class="status">{localStatus}</p>
  </section>

  <section class="card">
    <div class="section-title">
      <span class="pill">Multiplayer (WS)</span>
      <span>Server authoritative</span>
    </div>
    <div class="row" style="margin-bottom: 0.5rem;">
      <input placeholder="Your name" bind:value={myName} />
    </div>
    <div class="row" style="margin-bottom: 0.5rem;">
      <input type="number" min="2" max="8" bind:value={createNumPlayers} />
      <input type="number" bind:value={createSeed} placeholder="Seed" />
      <input type="number" min="8" max="30" bind:value={createTrackLen} placeholder="Track" />
      <input type="number" min="2" max="8" bind:value={createHorseCount} placeholder="Horses" />
      <button on:click={createRoom}>Create Room</button>
    </div>
    <div class="row" style="margin-bottom: 0.5rem;">
      <input placeholder="Room code" bind:value={roomCode} />
      <button on:click={joinRoom}>Join Room</button>
    </div>

    {#if serverState}
      <p>Room: {roomCode} ({roomId})</p>
      <p>Phase: {serverState.phase} • Current player: P{serverState.current_player + 1}</p>
      <p>Dice left: {serverState.dice.available.length}</p>
      <pre>{formatBoard(serverState)}</pre>
      <div class="row">
        <button on:click={() => submitRemoteAction({ type: 'roll' })}>Roll</button>
        <button
          on:click={() => submitRemoteAction({ type: 'place_tile', at: tilePos, effect: tileEffect })}
        >
          Place Tile
        </button>
        <button on:click={() => submitRemoteAction({ type: 'take_leg_bet', horse: betHorse })}>
          Take Leg Bet
        </button>
        <button
          on:click={() =>
            submitRemoteAction({ type: 'take_final_bet', kind: finalBetKind, horse: finalBetHorse })}
        >
          Final Bet
        </button>
      </div>
      <div class="row" style="margin-top: 0.5rem;">
        {#each serverPlayers as p}
          <div class="pill">P{p.id + 1}: {p.name}</div>
        {/each}
      </div>
      <div class="row" style="margin-top: 0.5rem;">
        {#each serverState.players as p, idx}
          <div class="pill">P{idx + 1} coins: {p.coins}</div>
        {/each}
      </div>
      <div class="log">
        <strong>Events:</strong>
        <ul>
          {#each serverEvents as evt}
            <li>{eventLabel(evt)}</li>
          {/each}
        </ul>
      </div>
    {/if}
    <p class="status">{serverStatus}</p>
  </section>
</main>
