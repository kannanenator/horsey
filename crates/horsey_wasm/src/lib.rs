use horsey_core::{
    apply_action as core_apply_action, legal_actions as core_legal, new_game as core_new, Action,
    GameState, PlayerId,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn new_game(
    num_players: u8,
    seed: u64,
    track_len: u8,
    horse_count: u8,
) -> Result<JsValue, JsValue> {
    let state = core_new(num_players, seed, track_len, horse_count);
    serde_wasm_bindgen::to_value(&state).map_err(|e| e.to_string().into())
}

#[wasm_bindgen]
pub fn legal_actions(state: JsValue, player: u8) -> Result<JsValue, JsValue> {
    let state: GameState = serde_wasm_bindgen::from_value(state)
        .map_err(|e| JsValue::from_str(&format!("Invalid state: {e}")))?;
    let actions = core_legal(&state, player as PlayerId);
    serde_wasm_bindgen::to_value(&actions).map_err(|e| e.to_string().into())
}

#[wasm_bindgen]
pub fn apply_action(state: JsValue, player: u8, action: JsValue) -> Result<JsValue, JsValue> {
    let state: GameState = serde_wasm_bindgen::from_value(state)
        .map_err(|e| JsValue::from_str(&format!("Invalid state: {e}")))?;
    let action: Action = serde_wasm_bindgen::from_value(action)
        .map_err(|e| JsValue::from_str(&format!("Invalid action: {e}")))?;

    let new_state = core_apply_action(&state, player as PlayerId, action)
        .map_err(|e| JsValue::from_str(&format!("{:?}", e)))?;
    serde_wasm_bindgen::to_value(&new_state).map_err(|e| e.to_string().into())
}

#[wasm_bindgen]
pub fn state_hash(state: JsValue) -> Result<String, JsValue> {
    let state: GameState = serde_wasm_bindgen::from_value(state)
        .map_err(|e| JsValue::from_str(&format!("Invalid state: {e}")))?;
    serde_json::to_string(&state).map_err(|e| e.to_string().into())
}
