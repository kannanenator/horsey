use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameState {
    pub turn: u32,
    pub log: Vec<String>,
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            turn: 0,
            log: vec!["Game start".to_string()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Action {
    IncrementTurn,
}

pub fn apply_action(state: &GameState, action: Action) -> GameState {
    match action {
        Action::IncrementTurn => {
            let mut new_state = state.clone();
            new_state.turn = new_state.turn.saturating_add(1);
            new_state
                .log
                .push(format!("Turn advanced to {}", new_state.turn));
            new_state
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increment_turn_updates_state() {
        let state = GameState::default();
        let next = apply_action(&state, Action::IncrementTurn);
        assert_eq!(next.turn, 1);
        assert_eq!(
            next.log.last().map(String::as_str),
            Some("Turn advanced to 1")
        );
    }
}
