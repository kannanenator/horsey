use horsey_core::{Action, GameState};
use serde::{Deserialize, Serialize};

pub type RoomCode = String;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    CreateRoom,
    JoinRoom { room_code: RoomCode },
    SubmitAction { room_code: RoomCode, action: Action },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    RoomState {
        room_code: RoomCode,
        state: GameState,
    },
    ActionAccepted {
        room_code: RoomCode,
        state: GameState,
    },
    ActionRejected {
        room_code: RoomCode,
        reason: String,
    },
}

pub fn encode_message<T: Serialize>(msg: &T) -> serde_json::Result<String> {
    serde_json::to_string(msg)
}

pub fn decode_client_message(raw: &str) -> serde_json::Result<ClientMessage> {
    serde_json::from_str(raw)
}
