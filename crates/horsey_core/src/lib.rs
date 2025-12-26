use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type CamelId = u8;
pub type PlayerId = u8;

pub const DEFAULT_TRACK_LEN: u8 = 16;
pub const CAMEL_COUNT: usize = 5;
pub const STARTING_COINS: i32 = 3;
const DEFAULT_SEED: u64 = 42;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameState {
    pub phase: Phase,
    pub track_len: u8,
    pub camels: Vec<CamelId>,
    pub board: Vec<Space>,
    pub dice: DiceState,
    pub players: Vec<PlayerState>,
    pub current_player: PlayerId,
    pub leg: LegState,
    /// Events recorded for the most recent action (cleared on each apply_action).
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Space {
    pub stack: Vec<CamelId>, // bottom -> top
    pub tile: Option<Tile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tile {
    pub owner: PlayerId,
    pub effect: TileEffect,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TileEffect {
    #[serde(rename = "oasis_plus_one")]
    OasisPlusOne,
    #[serde(rename = "mirage_minus_one")]
    MirageMinusOne,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiceState {
    pub available: Vec<CamelId>,
    #[serde(with = "serde_u64_string")]
    pub rng_seed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerState {
    pub coins: i32,
    pub leg_bets: Vec<LegBet>,
    pub final_bets: Vec<FinalBet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LegBet {
    pub camel: CamelId,
    pub payout: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinalBet {
    pub kind: FinalBetKind,
    pub camel: CamelId,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FinalBetKind {
    #[serde(rename = "winner")]
    Winner,
    #[serde(rename = "loser")]
    Loser,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LegState {
    pub leg_bet_supply: BTreeMap<CamelId, Vec<i32>>,
    pub rolled_count: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Phase {
    #[serde(rename = "setup")]
    Setup,
    #[serde(rename = "in_leg")]
    InLeg,
    #[serde(rename = "game_over")]
    GameOver { standings: Vec<(PlayerId, i32)> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Roll,
    PlaceTile { at: u8, effect: TileEffect },
    TakeLegBet { camel: CamelId },
    TakeFinalBet { kind: FinalBetKind, camel: CamelId },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Event {
    DieDrawn {
        camel: CamelId,
        value: u8,
    },
    CamelMoved {
        camel: CamelId,
        from: u8,
        to: u8,
        carried: Vec<CamelId>,
    },
    TileTriggered {
        at: u8,
        effect: TileEffect,
        owner: PlayerId,
    },
    CoinChange {
        player: PlayerId,
        delta: i32,
        reason: String,
    },
    LegEnded {
        standings: Vec<CamelId>,
    },
    GameEnded {
        standings: Vec<CamelId>,
        scores: Vec<(PlayerId, i32)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    InvalidPlayer,
    InvalidAction(String),
    NotPlayersTurn,
    PhaseMismatch,
}

mod serde_u64_string {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(value: &u64, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<u64, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        raw.parse::<u64>().map_err(serde::de::Error::custom)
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
        // xorshift64*
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x as u32
    }

    fn next_range(&mut self, max_exclusive: u32) -> u32 {
        if max_exclusive == 0 {
            0
        } else {
            self.next_u32() % max_exclusive
        }
    }

    fn next_roll(&mut self) -> u8 {
        (self.next_range(3) + 1) as u8
    }
}

pub fn new_game(num_players: u8, seed: u64) -> GameState {
    let track_len = DEFAULT_TRACK_LEN;
    let mut board = vec![
        Space {
            stack: Vec::new(),
            tile: None,
        };
        track_len as usize + 1
    ];
    let camels: Vec<CamelId> = (0..CAMEL_COUNT as CamelId).collect();
    let mut players = Vec::new();
    for _ in 0..num_players.max(2).min(8) {
        players.push(PlayerState {
            coins: STARTING_COINS,
            leg_bets: Vec::new(),
            final_bets: Vec::new(),
        });
    }

    let mut rng = Rng::new(if seed == 0 { DEFAULT_SEED } else { seed });
    // initial placement
    for camel in camels.iter().copied() {
        let roll = rng.next_roll();
        initial_place(&mut board, track_len, camel, roll);
    }

    GameState {
        phase: Phase::InLeg,
        track_len,
        camels,
        board,
        dice: DiceState {
            available: (0..CAMEL_COUNT as CamelId).collect(),
            rng_seed: rng.state,
        },
        players,
        current_player: 0,
        leg: LegState {
            leg_bet_supply: default_leg_bets(),
            rolled_count: 0,
        },
        events: Vec::new(),
    }
}

pub fn legal_actions(state: &GameState, player: PlayerId) -> Vec<Action> {
    let mut actions = Vec::new();
    if player as usize >= state.players.len() {
        return actions;
    }
    match state.phase {
        Phase::InLeg => {
            if player == state.current_player {
                if !state.dice.available.is_empty() {
                    actions.push(Action::Roll);
                }
                let player_tiles = find_player_tile(state, player);
                if player_tiles.is_none() {
                    for pos in 1..state.track_len {
                        if can_place_tile(state, pos) {
                            actions.push(Action::PlaceTile {
                                at: pos,
                                effect: TileEffect::OasisPlusOne,
                            });
                            actions.push(Action::PlaceTile {
                                at: pos,
                                effect: TileEffect::MirageMinusOne,
                            });
                        }
                    }
                }
                for camel in state.camels.iter().copied() {
                    if let Some(supply) = state.leg.leg_bet_supply.get(&camel) {
                        if !supply.is_empty() {
                            actions.push(Action::TakeLegBet { camel });
                        }
                    }
                    actions.push(Action::TakeFinalBet {
                        kind: FinalBetKind::Winner,
                        camel,
                    });
                    actions.push(Action::TakeFinalBet {
                        kind: FinalBetKind::Loser,
                        camel,
                    });
                }
            }
        }
        _ => {}
    }
    actions
}

pub fn apply_action(
    state: &GameState,
    player: PlayerId,
    action: Action,
) -> Result<GameState, GameError> {
    if player as usize >= state.players.len() {
        return Err(GameError::InvalidPlayer);
    }
    if !matches!(state.phase, Phase::InLeg) {
        return Err(GameError::PhaseMismatch);
    }
    if player != state.current_player {
        return Err(GameError::NotPlayersTurn);
    }

    let mut next = state.clone();
    next.events.clear();
    let mut rng = Rng::new(state.dice.rng_seed);

    match action {
        Action::Roll => {
            if next.dice.available.is_empty() {
                return Err(GameError::InvalidAction("no dice available".into()));
            }
            let die_index = rng.next_range(next.dice.available.len() as u32) as usize;
            let camel = next.dice.available.swap_remove(die_index);
            let roll = rng.next_roll();
            next.events.push(Event::DieDrawn { camel, value: roll });

            let (from, to, carried, tile_owner, tile_effect) = move_camel(&mut next, camel, roll);
            next.events.push(Event::CamelMoved {
                camel,
                from,
                to,
                carried,
            });
            if let Some((owner, effect)) = tile_owner.zip(tile_effect) {
                next.events.push(Event::TileTriggered {
                    at: to,
                    effect,
                    owner,
                });
                add_coins(&mut next, owner, 1, "Tile reward");
            }
            add_coins(&mut next, player, 1, "Rolled die");

            next.dice.rng_seed = rng.state;
            next.leg.rolled_count = next.leg.rolled_count.saturating_add(1);

            if camel_finished(&next, camel) {
                end_game(&mut next);
            } else if next.dice.available.is_empty() {
                end_leg(&mut next);
            } else {
                advance_player(&mut next);
            }
        }
        Action::PlaceTile { at, effect } => {
            if find_player_tile(&next, player).is_some() {
                return Err(GameError::InvalidAction(
                    "player already has a tile on board".into(),
                ));
            }
            if at == 0 || at >= next.track_len {
                return Err(GameError::InvalidAction(
                    "tile position out of range".into(),
                ));
            }
            if !can_place_tile(&next, at) {
                return Err(GameError::InvalidAction(
                    "cannot place tile adjacent to another or on occupied space".into(),
                ));
            }
            let space = next
                .board
                .get_mut(at as usize)
                .ok_or(GameError::InvalidAction("tile position invalid".into()))?;
            space.tile = Some(Tile {
                owner: player,
                effect,
            });
            advance_player(&mut next);
        }
        Action::TakeLegBet { camel } => {
            let supply = next
                .leg
                .leg_bet_supply
                .get_mut(&camel)
                .ok_or_else(|| GameError::InvalidAction("invalid camel for leg bet".into()))?;
            let payout = supply.pop().ok_or_else(|| {
                GameError::InvalidAction("no leg bet payout left for camel".into())
            })?;
            next.players[player as usize]
                .leg_bets
                .push(LegBet { camel, payout });
            advance_player(&mut next);
        }
        Action::TakeFinalBet { kind, camel } => {
            next.players[player as usize]
                .final_bets
                .push(FinalBet { kind, camel });
            advance_player(&mut next);
        }
    }

    Ok(next)
}

fn advance_player(state: &mut GameState) {
    state.current_player = (state.current_player + 1) % state.players.len() as u8;
}

fn add_coins(state: &mut GameState, player: PlayerId, delta: i32, reason: &str) {
    if let Some(p) = state.players.get_mut(player as usize) {
        p.coins += delta;
        state.events.push(Event::CoinChange {
            player,
            delta,
            reason: reason.to_string(),
        });
    }
}

fn camel_finished(state: &GameState, camel: CamelId) -> bool {
    camel_position(&state.board, camel)
        .map(|(pos, _)| pos as u8 >= state.track_len)
        .unwrap_or(false)
}

fn end_leg(state: &mut GameState) {
    let standings = camel_order(&state.board);
    payout_leg_bets(state, standings.first().copied(), standings.get(1).copied());
    state.events.push(Event::LegEnded {
        standings: standings.clone(),
    });
    state.leg.leg_bet_supply = default_leg_bets();
    state.leg.rolled_count = 0;
    state.dice.available = (0..CAMEL_COUNT as CamelId).collect();
    // keep current player rotated where it left off
    if standings
        .first()
        .map(|c| camel_finished(state, *c))
        .unwrap_or(false)
    {
        end_game(state);
    }
}

fn end_game(state: &mut GameState) {
    let camel_standings = camel_order(&state.board);
    let player_scores = payout_final_bets(state, &camel_standings);
    state.phase = Phase::GameOver {
        standings: player_scores.clone(),
    };
    state.events.push(Event::GameEnded {
        standings: camel_standings,
        scores: player_scores,
    });
}

fn default_leg_bets() -> BTreeMap<CamelId, Vec<i32>> {
    let mut map = BTreeMap::new();
    for camel in 0..CAMEL_COUNT as CamelId {
        map.insert(camel, vec![2, 3, 5]); // highest at end of vec (pop)
    }
    map
}

fn find_player_tile(state: &GameState, player: PlayerId) -> Option<u8> {
    state
        .board
        .iter()
        .enumerate()
        .find_map(|(idx, space)| match &space.tile {
            Some(tile) if tile.owner == player => Some(idx as u8),
            _ => None,
        })
}

fn can_place_tile(state: &GameState, pos: u8) -> bool {
    let idx = pos as usize;
    let neighbors = [pos.saturating_sub(1), pos, pos.saturating_add(1)];
    neighbors.iter().all(|p| {
        state
            .board
            .get(*p as usize)
            .map(|space| space.tile.is_none())
            .unwrap_or(true)
    }) && state
        .board
        .get(idx)
        .map(|space| space.stack.is_empty())
        .unwrap_or(false)
}

fn camel_order(board: &[Space]) -> Vec<CamelId> {
    let mut positions: Vec<(CamelId, i32, i32)> = Vec::new();
    for (pos, space) in board.iter().enumerate() {
        for (stack_idx, camel) in space.stack.iter().enumerate() {
            positions.push((*camel, pos as i32, stack_idx as i32));
        }
    }
    positions.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2)) // higher stack_idx = closer to top
            .then_with(|| a.0.cmp(&b.0))
    });
    positions.into_iter().map(|(camel, _, _)| camel).collect()
}

fn camel_position(board: &[Space], camel: CamelId) -> Option<(usize, usize)> {
    for (pos, space) in board.iter().enumerate() {
        for (idx, c) in space.stack.iter().enumerate() {
            if *c == camel {
                return Some((pos, idx));
            }
        }
    }
    None
}

fn move_camel(
    state: &mut GameState,
    camel: CamelId,
    distance: u8,
) -> (u8, u8, Vec<CamelId>, Option<PlayerId>, Option<TileEffect>) {
    let (pos, stack_idx) =
        camel_position(&state.board, camel).expect("camel must exist on board to move");
    let moving_stack: Vec<CamelId> = state.board[pos].stack.split_off(stack_idx);
    let target = pos as i32 + distance as i32;
    let mut target = target.clamp(0, state.track_len as i32) as u8;

    let mut tile_owner = None;
    let mut tile_effect = None;
    if let Some(space) = state.board.get(target as usize) {
        if let Some(tile) = &space.tile {
            tile_owner = Some(tile.owner);
            tile_effect = Some(tile.effect.clone());
            match tile.effect {
                TileEffect::OasisPlusOne => {
                    target = (target + 1).min(state.track_len);
                }
                TileEffect::MirageMinusOne => {
                    target = target.saturating_sub(1);
                }
            }
        }
    }

    place_moving_stack(
        &mut state.board,
        moving_stack.clone(),
        target,
        tile_effect == Some(TileEffect::MirageMinusOne),
    );

    (pos as u8, target, moving_stack, tile_owner, tile_effect)
}

fn place_moving_stack(board: &mut [Space], mut stack: Vec<CamelId>, target: u8, place_below: bool) {
    if let Some(space) = board.get_mut(target as usize) {
        if place_below {
            let mut new_stack = stack.clone();
            new_stack.extend(space.stack.clone());
            space.stack = new_stack;
        } else {
            space.stack.extend(stack.drain(..));
        }
    }
}

fn initial_place(board: &mut [Space], track_len: u8, camel: CamelId, distance: u8) {
    let origin = board.get_mut(0).expect("track must have start");
    origin.stack.push(camel);
    let target = (distance as usize).min(track_len as usize);
    let moving = origin.stack.split_off(origin.stack.len() - 1);
    place_moving_stack(board, moving, target as u8, false);
}

fn payout_leg_bets(state: &mut GameState, first: Option<CamelId>, second: Option<CamelId>) {
    for (pid, player) in state.players.iter_mut().enumerate() {
        for bet in player.leg_bets.drain(..) {
            let delta = if Some(bet.camel) == first {
                bet.payout
            } else if Some(bet.camel) == second {
                1
            } else {
                -1
            };
            player.coins += delta;
            state.events.push(Event::CoinChange {
                player: pid as PlayerId,
                delta,
                reason: "Leg bet resolved".into(),
            });
        }
    }
}

fn payout_final_bets(state: &mut GameState, standings: &[CamelId]) -> Vec<(PlayerId, i32)> {
    let mut winner_payouts = [8, 5, 3, 2, 1];
    let mut loser_payouts = [8, 5, 3, 2, 1];
    let winner = standings.first().copied();
    let loser = standings.last().copied();
    let mut winner_index = 0usize;
    let mut loser_index = 0usize;
    for (pid, player) in state.players.iter_mut().enumerate() {
        for bet in player.final_bets.iter() {
            let (correct, payout_table, idx_ref) = match bet.kind {
                FinalBetKind::Winner => (
                    Some(bet.camel) == winner,
                    &mut winner_payouts[..],
                    &mut winner_index,
                ),
                FinalBetKind::Loser => (
                    Some(bet.camel) == loser,
                    &mut loser_payouts[..],
                    &mut loser_index,
                ),
            };
            let delta = if correct {
                let payout = payout_table.get(*idx_ref).copied().unwrap_or(1);
                *idx_ref += 1;
                payout
            } else {
                -1
            };
            player.coins += delta;
            state.events.push(Event::CoinChange {
                player: pid as PlayerId,
                delta,
                reason: "Final bet resolved".into(),
            });
        }
    }
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| (idx as PlayerId, p.coins))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash_state(state: &GameState) -> String {
        serde_json::to_string(state).unwrap()
    }

    #[test]
    fn deterministic_replay() {
        let mut s1 = new_game(3, 123);
        let mut s2 = new_game(3, 123);
        // take a predictable sequence: roll until leg ends
        loop {
            let legal1 = legal_actions(&s1, s1.current_player);
            if let Some(Action::Roll) = legal1.iter().find(|a| matches!(a, Action::Roll)) {
                s1 = apply_action(&s1, s1.current_player, Action::Roll).unwrap();
                s2 = apply_action(&s2, s2.current_player, Action::Roll).unwrap();
            } else {
                break;
            }
        }
        assert_eq!(hash_state(&s1), hash_state(&s2));
    }

    #[test]
    fn moving_middle_carries_above_only() {
        let mut state = new_game(2, 1);
        state.board.iter_mut().for_each(|s| {
            s.stack.clear();
            s.tile = None;
        });
        state.board[3].stack = vec![0, 1, 2];
        let (from, to, carried, _, _) = move_camel(&mut state, 1, 2);
        assert_eq!((from, to), (3, 5));
        assert_eq!(carried, vec![1, 2]);
        assert_eq!(state.board[3].stack, vec![0]);
        assert_eq!(state.board[5].stack, vec![1, 2]);
    }

    #[test]
    fn tile_adjacency_rule_enforced() {
        let mut state = new_game(2, 2);
        state.board.iter_mut().for_each(|s| {
            s.stack.clear();
            s.tile = None;
        });
        let res = apply_action(
            &state,
            state.current_player,
            Action::PlaceTile {
                at: 3,
                effect: TileEffect::OasisPlusOne,
            },
        );
        assert!(res.is_ok());
        state = res.unwrap();
        let res2 = apply_action(
            &state,
            state.current_player,
            Action::PlaceTile {
                at: 4,
                effect: TileEffect::OasisPlusOne,
            },
        );
        assert!(matches!(res2, Err(GameError::InvalidAction(_))));
    }

    #[test]
    fn leg_scoring_sanity() {
        let mut state = new_game(2, 3);
        state.board.iter_mut().for_each(|s| {
            s.stack.clear();
            s.tile = None;
        });
        state.board[5].stack = vec![0];
        state.board[6].stack = vec![1, 2]; // camel 2 on top leads
        state.leg.leg_bet_supply.insert(2, vec![5]);
        let take_bet = apply_action(
            &state,
            state.current_player,
            Action::TakeLegBet { camel: 2 },
        )
        .unwrap();
        let mut bet_state = take_bet.clone();
        bet_state.dice.available = vec![2]; // ensure a final roll ends the leg
        let ended = apply_action(&bet_state, bet_state.current_player, Action::Roll).unwrap();
        // camel 2 first, camel 1 second
        let player0_coins = ended.players[0].coins;
        assert!(player0_coins > STARTING_COINS);
    }
}
