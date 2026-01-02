use horsey_core::{Action, Event, GameState, PlayerId};
use serde::{Deserialize, Serialize};

pub type RoomCode = String;
pub type RoomId = String;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: PlayerId,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    CreateRoom {
        num_players: u8,
        seed: Option<u64>,
        track_len: u8,
        horse_count: u8,
    },
    JoinRoom {
        room_code: RoomCode,
        name: String,
    },
    SubmitAction {
        room_id: RoomId,
        seq: u64,
        action: Action,
    },
    RequestSync {
        room_id: RoomId,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    RoomCreated {
        room_id: RoomId,
        room_code: RoomCode,
    },
    PlayerJoined {
        room_id: RoomId,
        players: Vec<PlayerInfo>,
    },
    RoomState {
        room_id: RoomId,
        state: GameState,
        current_player: PlayerId,
        players: Vec<PlayerInfo>,
    },
    ActionAccepted {
        seq: u64,
        state: GameState,
        events: Vec<Event>,
    },
    ActionRejected {
        seq: u64,
        reason: String,
    },
}

pub fn encode_message<T: Serialize>(msg: &T) -> serde_json::Result<String> {
    serde_json::to_string(msg)
}

pub fn decode_client_message(raw: &str) -> serde_json::Result<ClientMessage> {
    serde_json::from_str(raw)
}
