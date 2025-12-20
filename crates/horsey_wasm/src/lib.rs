use horsey_core::{apply_action as core_apply_action, Action, GameState};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn new_game() -> Result<JsValue, JsValue> {
    let state = GameState::default();
    serde_wasm_bindgen::to_value(&state).map_err(|e| e.to_string().into())
}

#[wasm_bindgen]
pub fn apply_action(state: JsValue, action: JsValue) -> Result<JsValue, JsValue> {
    let state: GameState = serde_wasm_bindgen::from_value(state)
        .map_err(|e| JsValue::from_str(&format!("Invalid state: {e}")))?;
    let action: Action = serde_wasm_bindgen::from_value(action)
        .map_err(|e| JsValue::from_str(&format!("Invalid action: {e}")))?;

    let new_state = core_apply_action(&state, action);
    serde_wasm_bindgen::to_value(&new_state).map_err(|e| e.to_string().into())
}
