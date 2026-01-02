use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    extract::State,
    response::IntoResponse,
    routing::get,
    Router,
};
use horsey_core::{apply_action, legal_actions, new_game, Action, Event, GameState, PlayerId};
use horsey_protocol::{
    decode_client_message, encode_message, ClientMessage, PlayerInfo, RoomCode, RoomId,
    ServerMessage,
};
use rand::{distributions::Alphanumeric, thread_rng, Rng};
use tokio::{
    net::TcpListener,
    sync::{broadcast, Mutex},
};
use tracing::{error, info, warn};

#[derive(Clone)]
struct AppState {
    rooms: Arc<Mutex<RoomManager>>,
}

struct RoomManager {
    rooms: HashMap<RoomId, Room>,
    code_to_id: HashMap<RoomCode, RoomId>,
}

struct Room {
    id: RoomId,
    state: GameState,
    players: Vec<PlayerInfo>,
    capacity: usize,
    broadcaster: broadcast::Sender<ServerMessage>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let state = AppState {
        rooms: Arc::new(Mutex::new(RoomManager::new())),
    };

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 3001));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind listener");
    info!("Horsey server listening on {addr}");

    axum::serve(listener, app).await.expect("server error");
}

async fn ws_handler(State(state): State<AppState>, ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    let mut room_receiver: Option<broadcast::Receiver<ServerMessage>> = None;
    let mut current_room: Option<RoomId> = None;
    let mut current_player: Option<PlayerId> = None;

    loop {
        if let Some(receiver) = room_receiver.as_mut() {
            tokio::select! {
                Some(msg) = socket.recv() => {
                    if !process_ws_message(msg, &mut socket, &state, &mut room_receiver, &mut current_room, &mut current_player).await {
                        break;
                    }
                }
                broadcast_msg = receiver.recv() => {
                    if let Ok(server_msg) = broadcast_msg {
                        if let Err(err) = send_server_message(&mut socket, &server_msg).await {
                            warn!("websocket send error: {err}");
                            break;
                        }
                    }
                }
            }
        } else if let Some(msg) = socket.recv().await {
            if !process_ws_message(
                msg,
                &mut socket,
                &state,
                &mut room_receiver,
                &mut current_room,
                &mut current_player,
            )
            .await
            {
                break;
            }
        } else {
            break;
        }
    }
}

async fn process_ws_message(
    msg: Result<Message, axum::Error>,
    socket: &mut WebSocket,
    state: &AppState,
    room_receiver: &mut Option<broadcast::Receiver<ServerMessage>>,
    current_room: &mut Option<RoomId>,
    current_player: &mut Option<PlayerId>,
) -> bool {
    match msg {
        Ok(Message::Text(text)) => {
            match decode_client_message(&text) {
                Ok(ClientMessage::CreateRoom {
                    num_players,
                    seed,
                    track_len,
                    horse_count,
                }) => {
                    let (created, broadcaster) = {
                        let mut manager = state.rooms.lock().await;
                        manager.create_room(
                            num_players,
                            seed.unwrap_or_default(),
                            track_len,
                            horse_count,
                        )
                    };
                    *current_room = Some(created.room_id.clone());
                    *room_receiver = Some(broadcaster.subscribe());
                    let response = ServerMessage::RoomCreated {
                        room_id: created.room_id.clone(),
                        room_code: created.room_code.clone(),
                    };
                    let _ = broadcaster.send(response.clone());
                    if let Err(err) = send_server_message(socket, &response).await {
                        warn!("failed to send create room response: {err}");
                        return false;
                    }
                }
                Ok(ClientMessage::JoinRoom { room_code, name }) => {
                    let join_result = {
                        let mut manager = state.rooms.lock().await;
                        manager.join_room(&room_code, name.clone())
                    };
                    match join_result {
                        Ok((room_id, player_id, players, state_snapshot, broadcaster)) => {
                            *current_room = Some(room_id.clone());
                            *current_player = Some(player_id);
                            *room_receiver = Some(broadcaster.subscribe());

                            let join_msg = ServerMessage::PlayerJoined {
                                room_id: room_id.clone(),
                                players: players.clone(),
                            };
                            let _ = broadcaster.send(join_msg.clone());

                            let current = state_snapshot.current_player;
                            let response = ServerMessage::RoomState {
                                room_id,
                                state: state_snapshot,
                                current_player: current,
                                players,
                            };
                            if let Err(err) = send_server_message(socket, &response).await {
                                warn!("failed to send join room response: {err}");
                                return false;
                            }
                        }
                        Err(reason) => {
                            let _ = send_server_message(
                                socket,
                                &ServerMessage::ActionRejected { seq: 0, reason },
                            )
                            .await;
                        }
                    }
                }
                Ok(ClientMessage::SubmitAction {
                    room_id,
                    seq,
                    action,
                }) => {
                    let (events, state_snapshot, broadcaster, maybe_player) = {
                        let mut manager = state.rooms.lock().await;
                        match current_player {
                            Some(pid) => {
                                match manager.apply_player_action(&room_id, *pid, action) {
                                    Ok((state, ev, bcast, player_id)) => {
                                        (ev, state, bcast, Some(player_id))
                                    }
                                    Err(reason) => {
                                        drop(manager);
                                        let _ = send_server_message(
                                            socket,
                                            &ServerMessage::ActionRejected { seq, reason },
                                        )
                                        .await;
                                        return true;
                                    }
                                }
                            }
                            None => {
                                drop(manager);
                                let _ = send_server_message(
                                    socket,
                                    &ServerMessage::ActionRejected {
                                        seq,
                                        reason: "Join a room first".into(),
                                    },
                                )
                                .await;
                                return true;
                            }
                        }
                    };
                    if let Some(pid) = maybe_player {
                        let _ = broadcaster.send(ServerMessage::ActionAccepted {
                            seq,
                            state: state_snapshot.clone(),
                            events: events.clone(),
                        });
                        let response = ServerMessage::ActionAccepted {
                            seq,
                            state: state_snapshot,
                            events,
                        };
                        if let Err(err) = send_server_message(socket, &response).await {
                            warn!("failed to send action accepted: {err}");
                            return false;
                        }
                        *current_player = Some(pid);
                    }
                }
                Ok(ClientMessage::RequestSync { room_id }) => {
                    let state_msg = {
                        let manager = state.rooms.lock().await;
                        match manager.rooms.get(&room_id) {
                            Some(room) => ServerMessage::RoomState {
                                room_id: room.id.clone(),
                                state: room.state.clone(),
                                current_player: room.state.current_player,
                                players: room.players.clone(),
                            },
                            None => {
                                let _ = send_server_message(
                                    socket,
                                    &ServerMessage::ActionRejected {
                                        seq: 0,
                                        reason: "Room not found".into(),
                                    },
                                )
                                .await;
                                return true;
                            }
                        }
                    };
                    if let Err(err) = send_server_message(socket, &state_msg).await {
                        warn!("failed to send sync: {err}");
                        return false;
                    }
                }
                Err(err) => {
                    warn!("failed to parse client message: {err}");
                }
            }
            true
        }
        Ok(Message::Close(_)) | Err(_) => false,
        _ => true,
    }
}

async fn send_server_message(socket: &mut WebSocket, msg: &ServerMessage) -> Result<(), String> {
    let payload = encode_message(msg).map_err(|err| {
        error!("failed to encode server message: {err}");
        err.to_string()
    })?;
    socket
        .send(Message::Text(payload))
        .await
        .map_err(|err| err.to_string())
}

impl RoomManager {
    fn new() -> Self {
        Self {
            rooms: HashMap::new(),
            code_to_id: HashMap::new(),
        }
    }

    fn create_room(
        &mut self,
        num_players: u8,
        seed: u64,
        track_len: u8,
        horse_count: u8,
    ) -> (CreatedRoom, broadcast::Sender<ServerMessage>) {
        let room_id = self.generate_id(8);
        let mut room_code = self.generate_code();
        while self.code_to_id.contains_key(&room_code) {
            room_code = self.generate_code();
        }

        let state = new_game(num_players, seed, track_len, horse_count);
        let capacity = state.players.len();
        let (broadcaster, _) = broadcast::channel(64);

        let room = Room {
            id: room_id.clone(),
            state,
            players: Vec::new(),
            capacity,
            broadcaster: broadcaster.clone(),
        };

        self.code_to_id.insert(room_code.clone(), room_id.clone());
        self.rooms.insert(room_id.clone(), room);

        (CreatedRoom { room_id, room_code }, broadcaster)
    }

    fn join_room(
        &mut self,
        room_code: &str,
        name: String,
    ) -> Result<
        (
            RoomId,
            PlayerId,
            Vec<PlayerInfo>,
            GameState,
            broadcast::Sender<ServerMessage>,
        ),
        String,
    > {
        let room_id = self
            .code_to_id
            .get(room_code)
            .ok_or_else(|| "Room not found".to_string())?
            .clone();
        let room = self
            .rooms
            .get_mut(&room_id)
            .ok_or_else(|| "Room missing".to_string())?;
        if room.players.len() >= room.capacity {
            return Err("Room full".into());
        }
        let player_id = room.players.len() as PlayerId;
        room.players.push(PlayerInfo {
            id: player_id,
            name,
        });

        Ok((
            room.id.clone(),
            player_id,
            room.players.clone(),
            room.state.clone(),
            room.broadcaster.clone(),
        ))
    }

    fn apply_player_action(
        &mut self,
        room_id: &str,
        player_id: PlayerId,
        action: Action,
    ) -> Result<
        (
            GameState,
            Vec<Event>,
            broadcast::Sender<ServerMessage>,
            PlayerId,
        ),
        String,
    > {
        let room = self
            .rooms
            .get_mut(room_id)
            .ok_or_else(|| "Room not found".to_string())?;

        if player_id as usize >= room.players.len() {
            return Err("Player not in room".into());
        }
        if player_id != room.state.current_player {
            return Err("Not your turn".into());
        }
        let legal = legal_actions(&room.state, player_id);
        if !legal.contains(&action) {
            return Err("Action not legal".into());
        }
        let next_state =
            apply_action(&room.state, player_id, action).map_err(|e| format!("{:?}", e))?;
        let events = next_state.events.clone();
        room.state = next_state.clone();
        Ok((
            next_state,
            events,
            room.broadcaster.clone(),
            room.state.current_player,
        ))
    }

    fn generate_code(&self) -> RoomCode {
        thread_rng()
            .sample_iter(&Alphanumeric)
            .take(4)
            .map(|c| char::from(c).to_ascii_uppercase())
            .collect()
    }

    fn generate_id(&self, len: usize) -> RoomId {
        thread_rng()
            .sample_iter(&Alphanumeric)
            .take(len)
            .map(|c| char::from(c))
            .collect()
    }
}

struct CreatedRoom {
    room_id: RoomId,
    room_code: RoomCode,
}
