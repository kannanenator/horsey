use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    extract::State,
    response::IntoResponse,
    routing::get,
    Router,
};
use horsey_core::{Action, GameState};
use horsey_protocol::{
    decode_client_message, encode_message, ClientMessage, RoomCode, ServerMessage,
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
    rooms: HashMap<RoomCode, Room>,
}

struct Room {
    state: GameState,
    broadcaster: broadcast::Sender<ServerMessage>,
}

impl RoomManager {
    fn new() -> Self {
        Self {
            rooms: HashMap::new(),
        }
    }

    fn create_room(&mut self) -> (RoomCode, GameState, broadcast::Sender<ServerMessage>) {
        let mut code = self.generate_code();
        while self.rooms.contains_key(&code) {
            code = self.generate_code();
        }
        let room = Room::new();
        let state = room.state.clone();
        let broadcaster = room.broadcaster.clone();
        self.rooms.insert(code.clone(), room);
        (code, state, broadcaster)
    }

    fn join_room(&self, code: &str) -> Option<(GameState, broadcast::Sender<ServerMessage>)> {
        self.rooms
            .get(code)
            .map(|room| (room.state.clone(), room.broadcaster.clone()))
    }

    fn apply_action(
        &mut self,
        code: &str,
        action: Action,
    ) -> Result<(GameState, broadcast::Sender<ServerMessage>), String> {
        let room = self.rooms.get_mut(code).ok_or("Room not found")?;
        room.state = horsey_core::apply_action(&room.state, action);
        let state = room.state.clone();
        let broadcaster = room.broadcaster.clone();
        Ok((state, broadcaster))
    }

    fn generate_code(&self) -> RoomCode {
        thread_rng()
            .sample_iter(&Alphanumeric)
            .take(4)
            .map(|c| char::from(c).to_ascii_uppercase())
            .collect()
    }
}

impl Room {
    fn new() -> Self {
        let (broadcaster, _) = broadcast::channel(32);
        Self {
            state: GameState::default(),
            broadcaster,
        }
    }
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

    loop {
        if let Some(receiver) = room_receiver.as_mut() {
            tokio::select! {
                Some(msg) = socket.recv() => {
                    if !process_ws_message(msg, &mut socket, &state, &mut room_receiver).await {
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
            if !process_ws_message(msg, &mut socket, &state, &mut room_receiver).await {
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
) -> bool {
    match msg {
        Ok(Message::Text(text)) => {
            match decode_client_message(&text) {
                Ok(ClientMessage::CreateRoom) => {
                    let (code, state_snapshot, broadcaster) = {
                        let mut manager = state.rooms.lock().await;
                        manager.create_room()
                    };

                    *room_receiver = Some(broadcaster.subscribe());

                    let response = ServerMessage::RoomState {
                        room_code: code,
                        state: state_snapshot,
                    };
                    if let Err(err) = send_server_message(socket, &response).await {
                        warn!("failed to send create room response: {err}");
                        return false;
                    }
                }
                Ok(ClientMessage::JoinRoom { room_code }) => {
                    let maybe_room = {
                        let manager = state.rooms.lock().await;
                        manager.join_room(&room_code)
                    };

                    match maybe_room {
                        Some((state_snapshot, broadcaster)) => {
                            *room_receiver = Some(broadcaster.subscribe());
                            let response = ServerMessage::RoomState {
                                room_code,
                                state: state_snapshot,
                            };
                            if let Err(err) = send_server_message(socket, &response).await {
                                warn!("failed to send join room response: {err}");
                                return false;
                            }
                        }
                        None => {
                            let response = ServerMessage::ActionRejected {
                                room_code,
                                reason: "Room not found".to_string(),
                            };
                            if let Err(err) = send_server_message(socket, &response).await {
                                warn!("failed to send rejection: {err}");
                                return false;
                            }
                        }
                    }
                }
                Ok(ClientMessage::SubmitAction { room_code, action }) => {
                    let update_result = {
                        let mut manager = state.rooms.lock().await;
                        manager.apply_action(&room_code, action)
                    };

                    match update_result {
                        Ok((new_state, broadcaster)) => {
                            let accepted = ServerMessage::ActionAccepted {
                                room_code: room_code.clone(),
                                state: new_state.clone(),
                            };
                            if let Err(err) = send_server_message(socket, &accepted).await {
                                warn!("failed to send acceptance: {err}");
                                return false;
                            }
                            let broadcast_msg = ServerMessage::RoomState {
                                room_code: room_code.clone(),
                                state: new_state,
                            };
                            let _ = broadcaster.send(broadcast_msg);
                        }
                        Err(reason) => {
                            let response = ServerMessage::ActionRejected { room_code, reason };
                            if let Err(err) = send_server_message(socket, &response).await {
                                warn!("failed to send rejection: {err}");
                                return false;
                            }
                        }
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
