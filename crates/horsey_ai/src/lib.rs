use horsey_core::{apply_action, legal_actions, Action, GameState, PlayerId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub difficulty: Difficulty,
    pub rollouts: u32,
    pub time_budget_ms: u32,
}

impl AiConfig {
    pub fn for_difficulty(difficulty: Difficulty) -> Self {
        match difficulty {
            Difficulty::Easy => Self {
                difficulty,
                rollouts: 0,
                time_budget_ms: 0,
            },
            Difficulty::Medium => Self {
                difficulty,
                rollouts: 100,
                time_budget_ms: 50,
            },
            Difficulty::Hard => Self {
                difficulty,
                rollouts: 400,
                time_budget_ms: 120,
            },
        }
    }
}

#[derive(Clone)]
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x as u32
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }

    fn pick_index(&mut self, len: usize) -> usize {
        if len == 0 {
            0
        } else {
            (self.next_u32() as usize) % len
        }
    }
}

pub fn choose_action(state: &GameState, player: PlayerId, cfg: &AiConfig, ai_seed: u64) -> Action {
    let legal = legal_actions(state, player);
    if legal.len() == 1 {
        return legal[0].clone();
    }
    if legal.is_empty() {
        return Action::Roll;
    }

    let seed = ai_seed ^ fingerprint_state(state);
    let mut rng = Rng::new(seed);

    match cfg.difficulty {
        Difficulty::Easy => choose_easy(&legal, &mut rng),
        Difficulty::Medium | Difficulty::Hard => {
            choose_monte_carlo(state, player, cfg, &legal, rng)
        }
    }
}

fn choose_easy(legal: &[Action], rng: &mut Rng) -> Action {
    let roll_index = legal.iter().position(|a| matches!(a, Action::Roll));
    if let Some(idx) = roll_index {
        if rng.next_f32() < 0.6 {
            return legal[idx].clone();
        }
    }
    legal[rng.pick_index(legal.len())].clone()
}

fn choose_monte_carlo(
    state: &GameState,
    player: PlayerId,
    cfg: &AiConfig,
    legal: &[Action],
    mut rng: Rng,
) -> Action {
    let max_rollouts = rollout_cap(cfg);
    let mut best_action = legal[0].clone();
    let mut best_score = f32::NEG_INFINITY;

    for action in legal.iter().cloned() {
        let mut total = 0.0;
        let mut count = 0;
        for _ in 0..max_rollouts {
            let score = rollout_score(state, player, &action, &mut rng);
            total += score;
            count += 1;
        }
        let avg = if count == 0 {
            0.0
        } else {
            total / count as f32
        };
        if avg > best_score {
            best_score = avg;
            best_action = action;
        }
    }

    best_action
}

fn rollout_cap(cfg: &AiConfig) -> u32 {
    if cfg.time_budget_ms == 0 {
        cfg.rollouts.max(1)
    } else {
        let time_capped = cfg.time_budget_ms.saturating_mul(10).max(1);
        cfg.rollouts.max(1).min(time_capped)
    }
}

fn rollout_score(state: &GameState, player: PlayerId, action: &Action, rng: &mut Rng) -> f32 {
    let mut sim = match apply_action(state, player, action.clone()) {
        Ok(s) => s,
        Err(_) => return -1000.0,
    };

    let mut steps = 0;
    while steps < 50 {
        if sim
            .events
            .iter()
            .any(|e| matches!(e, horsey_core::Event::GameEnded { .. }))
        {
            break;
        }
        if sim
            .events
            .iter()
            .any(|e| matches!(e, horsey_core::Event::LegEnded { .. }))
        {
            break;
        }
        let current = sim.current_player;
        let legal = legal_actions(&sim, current);
        if legal.is_empty() {
            break;
        }
        let pick = default_policy_pick(&legal, rng);
        match apply_action(&sim, current, pick) {
            Ok(next) => sim = next,
            Err(_) => break,
        }
        steps += 1;
    }

    score_state(&sim, player)
}

fn default_policy_pick(legal: &[Action], rng: &mut Rng) -> Action {
    let roll_index = legal.iter().position(|a| matches!(a, Action::Roll));
    if let Some(idx) = roll_index {
        return legal[idx].clone();
    }
    legal[rng.pick_index(legal.len())].clone()
}

fn score_state(state: &GameState, player: PlayerId) -> f32 {
    let ai_coins = state
        .players
        .get(player as usize)
        .map(|p| p.coins)
        .unwrap_or(0) as f32;
    let mut total = 0.0;
    let mut count = 0.0;
    for (idx, p) in state.players.iter().enumerate() {
        if idx as PlayerId == player {
            continue;
        }
        total += p.coins as f32;
        count += 1.0;
    }
    let avg = if count == 0.0 { 0.0 } else { total / count };
    ai_coins - avg
}

fn fingerprint_state(state: &GameState) -> u64 {
    let json = serde_json::to_string(state).unwrap_or_default();
    let mut hash: u64 = 14695981039346656037;
    for byte in json.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use horsey_core::{new_game, DEFAULT_HORSE_COUNT, DEFAULT_TRACK_LEN};

    #[test]
    fn returns_legal_action() {
        let state = new_game(3, 7, DEFAULT_TRACK_LEN, DEFAULT_HORSE_COUNT);
        let cfg = AiConfig::for_difficulty(Difficulty::Medium);
        let action = choose_action(&state, state.current_player, &cfg, 99);
        let legal = legal_actions(&state, state.current_player);
        assert!(legal.contains(&action));
    }

    #[test]
    fn deterministic_with_same_seed() {
        let state = new_game(3, 7, DEFAULT_TRACK_LEN, DEFAULT_HORSE_COUNT);
        let cfg = AiConfig::for_difficulty(Difficulty::Hard);
        let a1 = choose_action(&state, state.current_player, &cfg, 1234);
        let a2 = choose_action(&state, state.current_player, &cfg, 1234);
        assert_eq!(a1, a2);
    }

    #[test]
    fn handles_edge_state() {
        let mut state = new_game(2, 2, DEFAULT_TRACK_LEN, DEFAULT_HORSE_COUNT);
        state.dice.available.clear();
        let cfg = AiConfig::for_difficulty(Difficulty::Easy);
        let action = choose_action(&state, state.current_player, &cfg, 1);
        let legal = legal_actions(&state, state.current_player);
        assert!(legal.contains(&action));
    }
}
