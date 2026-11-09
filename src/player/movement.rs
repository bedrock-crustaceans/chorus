use crate::core::config::MovementConfig;
use crate::player::PendingTeleport;
use bevy_ecs::prelude::Component;
use glam::Vec3;
use std::collections::VecDeque;

const HORIZONTAL_PER_TICK: f32 = 0.6;
const VERTICAL_PER_TICK: f32 = 0.8;
const VERTICAL_SLACK: f32 = 1.5;
const FLIGHT_MULTIPLIER: f32 = 3.0;
const MAX_TICKS: i64 = 20;
const VIOLATION_WINDOW_TICKS: i64 = 100;

#[derive(Component, Default, Debug)]
pub struct MovementState {
    last_tick: Option<i64>,
    credit: f32,
    violations: VecDeque<i64>,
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
        self.last_tick.map_or(MAX_TICKS, |last| (tick - last).clamp(1, MAX_TICKS))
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

    pub fn review(&mut self, pending: &mut PendingTeleport, limits: &MovementConfig, from: Vec3, to: Vec3, tick: i64, flight: bool) -> MoveReview {
        if !pending.accepts(to) {
            self.last_tick = None;
            return MoveReview::AwaitingTeleport;
        }

        MoveReview::Verdict(evaluate_move(self, limits, from, to, tick, flight))
    }
}

pub fn evaluate_move(state: &mut MovementState, limits: &MovementConfig, from: Vec3, to: Vec3, tick: i64, flight: bool) -> MoveVerdict {
    let ticks = state.ticks_since_last(tick) as f32;
    let multiplier = if flight { FLIGHT_MULTIPLIER } else { 1.0 };

    let delta = to - from;
    let horizontal = delta.x.hypot(delta.z);
    let base = HORIZONTAL_PER_TICK * multiplier * ticks;
    let overshoot = (horizontal - base).max(0.0);
    let too_far = overshoot > state.credit;
    let too_high = !flight && delta.y > VERTICAL_PER_TICK * ticks + VERTICAL_SLACK;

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
        let mut pending = PendingTeleport(Some(Vec3::new(500.0, 70.0, 500.0)));
        let from = Vec3::new(500.0, 70.0, 500.0);

        for tick in 0..50 {
            let review = state.review(&mut pending, &limits(), from, Vec3::new(0.0, 64.0, 0.0), tick, false);
            assert!(matches!(review, MoveReview::AwaitingTeleport));
        }
        assert_eq!(state.violations(), 0);

        let review = state.review(&mut pending, &limits(), from, Vec3::new(500.2, 70.0, 500.0), 51, false);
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
