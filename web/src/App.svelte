<script lang="ts">
  import { onMount } from 'svelte';
  import { applyAction, newGame } from './lib/wasm';

  type GameState = { turn: number; log: string[] };

  type ServerMessage =
    | { type: 'room_state'; room_code: string; state: GameState }
    | { type: 'action_accepted'; room_code: string; state: GameState }
    | { type: 'action_rejected'; room_code: string; reason: string };

  let localState: GameState | null = null;
  let serverState: GameState | null = null;
  let loadingWasm = true;

  let ws: WebSocket | null = null;
  let roomCodeInput = '';
  let joinedRoom = '';
  let lastMessage = '';
  let connectionStatus: 'disconnected' | 'connecting' | 'connected' | 'error' = 'disconnected';
  const serverUrl = 'ws://localhost:3001/ws';

  onMount(async () => {
    await startLocalGame();
  });

  async function startLocalGame() {
    const state = await newGame();
    localState = state as GameState;
    loadingWasm = false;
  }

  async function nextLocalTurn() {
    if (!localState) return;
    const updated = await applyAction(localState, 'IncrementTurn');
    localState = updated as GameState;
  }

  function setupSocket(socket: WebSocket) {
    socket.onopen = () => {
      connectionStatus = 'connected';
      lastMessage = 'Connected to server';
    };
    socket.onclose = () => {
      connectionStatus = 'disconnected';
      lastMessage = 'Connection closed';
      ws = null;
    };
    socket.onerror = () => {
      connectionStatus = 'error';
      lastMessage = 'WebSocket error';
    };
    socket.onmessage = (event) => {
      handleServerMessage(event.data);
    };
  }

  async function ensureSocket(): Promise<WebSocket> {
    if (ws && ws.readyState === WebSocket.OPEN) {
      return ws;
    }

    if (ws && ws.readyState === WebSocket.CONNECTING) {
      return new Promise((resolve) => {
        ws?.addEventListener('open', () => resolve(ws as WebSocket), { once: true });
      });
    }

    connectionStatus = 'connecting';
    const socket = new WebSocket(serverUrl);
    ws = socket;
    setupSocket(socket);

    return new Promise((resolve, reject) => {
      socket.addEventListener('open', () => resolve(socket), { once: true });
      socket.addEventListener('error', (event) => reject(event), { once: true });
    });
  }

  function handleServerMessage(raw: string) {
    try {
      const data = JSON.parse(raw) as ServerMessage;
      if (data.type === 'room_state') {
        joinedRoom = data.room_code;
        serverState = data.state;
        roomCodeInput = data.room_code;
        lastMessage = `Joined room ${data.room_code}`;
      } else if (data.type === 'action_accepted') {
        serverState = data.state;
        joinedRoom = data.room_code;
        lastMessage = 'Action accepted';
      } else if (data.type === 'action_rejected') {
        lastMessage = `Rejected: ${data.reason}`;
      }
    } catch (err) {
      console.error('Failed to parse server message', err);
    }
  }

  async function createRoom() {
    const socket = await ensureSocket();
    socket.send(JSON.stringify({ type: 'create_room' }));
  }

  async function joinRoom() {
    const code = roomCodeInput.trim().toUpperCase();
    if (!code) return;
    const socket = await ensureSocket();
    socket.send(JSON.stringify({ type: 'join_room', room_code: code }));
  }

  async function nextServerTurn() {
    if (!joinedRoom) {
      lastMessage = 'Join a room first';
      return;
    }
    const socket = await ensureSocket();
    socket.send(
      JSON.stringify({ type: 'submit_action', room_code: joinedRoom, action: 'IncrementTurn' })
    );
  }
</script>

<main>
  <h1>🐎 Horsey</h1>
  <p class="status">Toy engine for local + multiplayer testing</p>

  <section class="card">
    <div class="section-title">
      <span class="pill">Solo (WASM)</span>
      <span>Play locally in-browser</span>
    </div>
    {#if loadingWasm}
      <p>Loading WASM…</p>
    {:else}
      <div class="row" style="align-items: center; justify-content: space-between;">
        <div>
          <div class="pill">Turn {localState?.turn ?? 0}</div>
          <ul class="log">
            {#each localState?.log ?? [] as entry}
              <li>{entry}</li>
            {/each}
          </ul>
        </div>
        <button on:click={nextLocalTurn}>Next Turn</button>
      </div>
    {/if}
  </section>

  <section class="card">
    <div class="section-title">
      <span class="pill">Multiplayer (WS)</span>
      <span>Server authoritative rooms</span>
    </div>
    <div class="row" style="align-items: center;">
      <div class="pill">Status: {connectionStatus}</div>
      {#if joinedRoom}
        <div class="pill">Room: {joinedRoom}</div>
      {/if}
    </div>
    <div class="row" style="margin-top: 0.75rem;">
      <button on:click={createRoom}>Create Room</button>
      <div style="flex: 1; min-width: 220px;">
        <input
          placeholder="Room code"
          bind:value={roomCodeInput}
          on:keydown={(e) => e.key === 'Enter' && joinRoom()}
        />
      </div>
      <button on:click={joinRoom}>Join Room</button>
    </div>

    <div class="row" style="margin-top: 1rem; align-items: center; justify-content: space-between;">
      <div>
        <div class="pill">Turn {serverState?.turn ?? 0}</div>
        <ul class="log">
          {#each serverState?.log ?? [] as entry}
            <li>{entry}</li>
          {/each}
        </ul>
      </div>
      <button on:click={nextServerTurn} disabled={!joinedRoom}>Next Turn</button>
    </div>

    {#if lastMessage}
      <p class="status" style="margin-top: 0.75rem;">{lastMessage}</p>
    {/if}
  </section>
</main>
