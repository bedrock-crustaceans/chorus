use crate::form::PendingForms;
use crate::movement::Landing;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PendingTeleport;
use crate::player::PlayerFlags;
use crate::player::effect::{JUMP_RISE_PER_LEVEL, MoveAllowance};
use crate::player::movement::MovementAbilities;
use crate::player::movement::limits::MovementLimitsConfig as MovementConfig;
use crate::protocol::{BedrockProtocol, PacketReceived};
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_ecs::prelude::{Component, MessageReader, Query, With};
use glam::Vec3;
use std::collections::VecDeque;

const HORIZONTAL_PER_TICK: f32 = 0.6;
const VERTICAL_PER_TICK: f32 = 0.8;
const VERTICAL_SLACK: f32 = 1.5;
const FLIGHT_MULTIPLIER: f32 = 3.0;
const GLIDE_SPEED_MULTIPLIER: f32 = 2.0;
const MAX_TICKS: i64 = 20;
const VIOLATION_WINDOW_TICKS: i64 = 100;

#[derive(Component, Default, Debug)]
pub struct MovementState {
    last_tick: Option<i64>,
    credit: f32,
    violations: VecDeque<i64>,
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq)]
pub struct Locomotion {
    pub grounded: bool,
    pub simulated: bool,
    travelled: f32,
    landing: Option<Landing>,
}

impl Locomotion {
    pub fn land(&mut self, landing: Landing) {
        self.landing = Some(landing);
    }

    pub fn take_landing(&mut self) -> Option<Landing> {
        self.landing.take()
    }

    pub fn travel(&mut self, from: Vec3, to: Vec3) {
        self.travelled += (to - from).with_y(0.0).length();
    }

    pub fn take_travelled(&mut self) -> f32 {
        std::mem::take(&mut self.travelled)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MoveVerdict {
    Accepted,
    Rejected,
    Kick,
}

pub enum MoveReview {
    AwaitingTeleport,
    Verdict(MoveVerdict),
}

impl MovementState {
    pub fn violations(&self) -> usize {
        self.violations.len()
    }

    fn ticks_since_last(&self, tick: i64) -> i64 {
        self.last_tick.map_or(1, |last| (tick - last).clamp(1, MAX_TICKS))
    }

    fn record_violation(&mut self, tick: i64, max_violations: u32) -> MoveVerdict {
        while self.violations.front().is_some_and(|&oldest| tick - oldest >= VIOLATION_WINDOW_TICKS) {
            self.violations.pop_front();
        }
        self.violations.push_back(tick);

        if self.violations.len() >= max_violations as usize {
            MoveVerdict::Kick
        } else {
            MoveVerdict::Rejected
        }
    }

    pub fn review(&mut self, pending: &mut PendingTeleport, limits: &MovementConfig, from: Vec3, to: Vec3, tick: i64, flight: bool, allowance: MoveAllowance) -> MoveReview {
        if !pending.accepts(to) {
            self.last_tick = None;
            return MoveReview::AwaitingTeleport;
        }

        MoveReview::Verdict(evaluate_move_with(self, limits, from, to, tick, flight, allowance))
    }
}

pub const CHEST_ARMOR_SLOT: usize = 1;
pub const FEET_ARMOR_SLOT: usize = 3;

pub fn stop_gliding_without_ability(
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    mut players: Query<(&Session, &mut PlayerFlags, &MovementAbilities), With<PendingForms>>,
) {
    for ev in inputs.read() {
        let Ok((session, mut flags, abilities)) = players.get_mut(ev.entity) else { continue };
        if session.get_state() == SessionState::Play && flags.gliding && !abilities.can_glide {
            flags.gliding = false;
        }
    }
}

pub fn glide_allowance(allowance: MoveAllowance, gliding: bool) -> MoveAllowance {
    if gliding {
        MoveAllowance {
            speed: allowance.speed.max(GLIDE_SPEED_MULTIPLIER),
            ..allowance
        }
    } else {
        allowance
    }
}

pub fn evaluate_move(state: &mut MovementState, limits: &MovementConfig, from: Vec3, to: Vec3, tick: i64, flight: bool) -> MoveVerdict {
    evaluate_move_with(state, limits, from, to, tick, flight, MoveAllowance::default())
}

pub fn evaluate_move_with(state: &mut MovementState, limits: &MovementConfig, from: Vec3, to: Vec3, tick: i64, flight: bool, allowance: MoveAllowance) -> MoveVerdict {
    let ticks = state.ticks_since_last(tick) as f32;
    let multiplier = if flight { FLIGHT_MULTIPLIER } else { 1.0 };

    let delta = to - from;
    let horizontal = delta.x.hypot(delta.z);
    let base = HORIZONTAL_PER_TICK * multiplier * allowance.speed.max(1.0) * ticks;
    let overshoot = (horizontal - base).max(0.0);
    let too_far = overshoot > state.credit;
    let rise_per_tick = VERTICAL_PER_TICK + JUMP_RISE_PER_LEVEL * allowance.jump as f32;
    let rise = if flight { base } else { rise_per_tick * ticks };
    let too_high = delta.y > rise + VERTICAL_SLACK;

    if too_far || too_high {
        return state.record_violation(tick, limits.max_violations);
    }

    state.credit = (state.credit - overshoot + (base - horizontal).max(0.0)).clamp(0.0, limits.burst_blocks.max(0.0));
    state.last_tick = Some(tick);
    MoveVerdict::Accepted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_sums_horizontal_distance_and_is_taken_once() {
        let mut locomotion = Locomotion::default();
        locomotion.travel(Vec3::new(0.0, 64.0, 0.0), Vec3::new(3.0, 70.0, 4.0));
        locomotion.travel(Vec3::new(3.0, 70.0, 4.0), Vec3::new(3.0, 60.0, 4.0));
        assert_eq!(locomotion.take_travelled(), 5.0);
        assert_eq!(locomotion.take_travelled(), 0.0);
    }

    fn limits() -> MovementConfig {
        MovementConfig::default()
    }

    fn walk(state: &mut MovementState, from: &mut Vec3, step: Vec3, tick: i64, flight: bool) -> MoveVerdict {
        let to = *from + step;
        let verdict = evaluate_move(state, &limits(), *from, to, tick, flight);
        if verdict == MoveVerdict::Accepted {
            *from = to;
        }
        verdict
    }

    #[test]
    fn normal_walking_is_accepted() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        for tick in 0..200 {
            assert_eq!(walk(&mut state, &mut position, Vec3::new(0.22, 0.0, 0.0), tick, false), MoveVerdict::Accepted);
        }
        assert_eq!(state.violations(), 0);
    }

    #[test]
    fn gliding_allows_elytra_speed_without_violations() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 200.0, 0.0);
        let allowance = glide_allowance(MoveAllowance::default(), true);
        for tick in 0..100 {
            let to = position + Vec3::new(1.7, -0.4, 0.0);
            assert_eq!(evaluate_move_with(&mut state, &limits(), position, to, tick, true, allowance), MoveVerdict::Accepted);
            position = to;
        }
        let mut walker = MovementState::default();
        let mut start = Vec3::new(0.0, 200.0, 0.0);
        let mut rejected = false;
        for tick in 0..100 {
            let to = start + Vec3::new(1.7, 0.0, 0.0);
            if evaluate_move(&mut walker, &limits(), start, to, tick, false) != MoveVerdict::Accepted {
                rejected = true;
                break;
            }
            start = to;
        }
        assert!(rejected);
        assert_eq!(glide_allowance(MoveAllowance::default(), false), MoveAllowance::default());
    }

    #[test]
    fn sprint_jump_is_accepted() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        let rises = [0.42, 0.33, 0.25, 0.17, 0.08, 0.0, -0.08, -0.16, -0.23, -0.3, -0.37];
        for (tick, rise) in rises.into_iter().enumerate() {
            assert_eq!(walk(&mut state, &mut position, Vec3::new(0.36, rise, 0.0), tick as i64, false), MoveVerdict::Accepted);
        }
    }

    #[test]
    fn long_idle_then_burst_is_bounded() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        for tick in 0..100 {
            walk(&mut state, &mut position, Vec3::ZERO, tick, false);
        }
        assert_eq!(walk(&mut state, &mut position, Vec3::new(8.0, 0.0, 0.0), 101, false), MoveVerdict::Accepted);
        assert_eq!(walk(&mut state, &mut position, Vec3::new(8.0, 0.0, 0.0), 102, false), MoveVerdict::Rejected);

        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        for tick in 0..100 {
            walk(&mut state, &mut position, Vec3::ZERO, tick, false);
        }
        assert_eq!(walk(&mut state, &mut position, Vec3::new(30.0, 0.0, 0.0), 1000, false), MoveVerdict::Rejected);
    }

    #[test]
    fn a_teleport_in_flight_is_not_counted() {
        let mut state = MovementState::default();
        let mut pending = PendingTeleport::to(Vec3::new(500.0, 70.0, 500.0));
        let from = Vec3::new(500.0, 70.0, 500.0);

        for tick in 0..50 {
            let review = state.review(&mut pending, &limits(), from, Vec3::new(0.0, 64.0, 0.0), tick, false, MoveAllowance::default());
            assert!(matches!(review, MoveReview::AwaitingTeleport));
        }
        assert_eq!(state.violations(), 0);

        let review = state.review(&mut pending, &limits(), from, Vec3::new(500.2, 70.0, 500.0), 51, false, MoveAllowance::default());
        assert!(matches!(review, MoveReview::Verdict(MoveVerdict::Accepted)));
        assert!(!pending.is_pending());
    }

    #[test]
    fn flight_relaxes_horizontal_and_vertical_limits() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        assert_eq!(walk(&mut state, &mut position, Vec3::new(1.2, 3.0, 0.0), 0, true), MoveVerdict::Accepted);
        assert_eq!(walk(&mut state, &mut position, Vec3::new(1.2, 3.0, 0.0), 1, true), MoveVerdict::Accepted);

        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        walk(&mut state, &mut position, Vec3::ZERO, 0, false);
        assert_eq!(walk(&mut state, &mut position, Vec3::new(0.0, 3.0, 0.0), 1, false), MoveVerdict::Rejected);
    }

    #[test]
    fn speed_raises_the_horizontal_limit_and_jump_boost_the_vertical_one() {
        let fast = MoveAllowance { speed: 1.4, jump: 0 };
        let from = Vec3::new(0.0, 64.0, 0.0);
        let run = |allowance: MoveAllowance| {
            let mut state = MovementState::default();
            let mut position = from;
            (0..60)
                .map(|tick| {
                    let to = position + Vec3::new(0.8, 0.0, 0.0);
                    let verdict = evaluate_move_with(&mut state, &limits(), position, to, tick, false, allowance);
                    if verdict == MoveVerdict::Accepted {
                        position = to;
                    }
                    verdict
                })
                .collect::<Vec<_>>()
        };
        assert!(run(fast).iter().all(|verdict| *verdict == MoveVerdict::Accepted));
        assert!(run(MoveAllowance::default()).contains(&MoveVerdict::Rejected));

        let leap = Vec3::new(0.0, 2.6, 0.0);
        let mut state = MovementState::default();
        evaluate_move(&mut state, &limits(), from, from, 0, false);
        assert_eq!(evaluate_move(&mut state, &limits(), from, from + leap, 1, false), MoveVerdict::Rejected);

        let boosted = MoveAllowance { speed: 1.0, jump: 8 };
        let mut state = MovementState::default();
        evaluate_move(&mut state, &limits(), from, from, 0, false);
        assert_eq!(evaluate_move_with(&mut state, &limits(), from, from + leap, 1, false, boosted), MoveVerdict::Accepted);
    }

    #[test]
    fn slowness_never_tightens_the_limit() {
        let slow = MoveAllowance { speed: 0.5, jump: 0 };
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        for tick in 0..50 {
            let to = position + Vec3::new(0.22, 0.0, 0.0);
            assert_eq!(evaluate_move_with(&mut state, &limits(), position, to, tick, false, slow), MoveVerdict::Accepted);
            position = to;
        }
    }

    #[test]
    fn the_first_move_after_a_teleport_gets_one_tick_of_budget() {
        let limits = MovementConfig { burst_blocks: 0.0, ..limits() };
        let from = Vec3::new(0.0, 64.0, 0.0);
        let mut state = MovementState::default();
        assert_eq!(evaluate_move(&mut state, &limits, from, from + Vec3::new(5.0, 0.0, 0.0), 0, false), MoveVerdict::Rejected);
        let mut state = MovementState::default();
        assert_eq!(evaluate_move(&mut state, &limits, from, from + Vec3::new(0.0, 5.0, 0.0), 0, false), MoveVerdict::Rejected);
        let mut state = MovementState::default();
        assert_eq!(evaluate_move(&mut state, &limits, from, from + Vec3::new(0.5, 0.4, 0.0), 0, false), MoveVerdict::Accepted);
    }

    #[test]
    fn flight_and_gliding_cannot_rise_faster_than_they_can_fly() {
        let from = Vec3::new(0.0, 64.0, 0.0);
        let glide = glide_allowance(MoveAllowance::default(), true);
        let mut state = MovementState::default();
        evaluate_move_with(&mut state, &limits(), from, from, 0, true, glide);
        assert_eq!(evaluate_move_with(&mut state, &limits(), from, from + Vec3::new(0.0, 3.0, 0.0), 1, true, glide), MoveVerdict::Accepted);
        assert_eq!(evaluate_move_with(&mut state, &limits(), from, from + Vec3::new(0.0, 20.0, 0.0), 2, true, glide), MoveVerdict::Rejected);
        let mut state = MovementState::default();
        evaluate_move(&mut state, &limits(), from, from, 0, true);
        assert_eq!(evaluate_move(&mut state, &limits(), from, from + Vec3::new(0.0, 10.0, 0.0), 1, true), MoveVerdict::Rejected);
    }

    #[test]
    fn flight_still_has_a_horizontal_limit() {
        let mut state = MovementState::default();
        let mut position = Vec3::new(0.0, 64.0, 0.0);
        walk(&mut state, &mut position, Vec3::ZERO, 0, true);
        assert_eq!(walk(&mut state, &mut position, Vec3::new(40.0, 0.0, 0.0), 1, true), MoveVerdict::Rejected);
    }

    #[test]
    fn violations_kick_inside_the_window_and_expire_outside_it() {
        let limits = MovementConfig { max_violations: 3, ..limits() };
        let from = Vec3::new(0.0, 64.0, 0.0);
        let far = Vec3::new(100.0, 64.0, 0.0);

        let mut state = MovementState::default();
        evaluate_move(&mut state, &limits, from, from, 0, false);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 1, false), MoveVerdict::Rejected);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 2, false), MoveVerdict::Rejected);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 3, false), MoveVerdict::Kick);

        let mut state = MovementState::default();
        evaluate_move(&mut state, &limits, from, from, 0, false);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 1, false), MoveVerdict::Rejected);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 2, false), MoveVerdict::Rejected);
        assert_eq!(evaluate_move(&mut state, &limits, from, far, 200, false), MoveVerdict::Rejected);
        assert_eq!(state.violations(), 1);
    }
}
