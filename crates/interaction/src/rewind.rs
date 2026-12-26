use chorus_math::Aabb;
use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::time::Duration;

pub const HISTORY_TICKS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RewindRules {
    pub tick_length: Duration,
    pub interpolation_ticks: f32,
    pub tolerance_ticks: u32,
}

impl RewindRules {
    /// How many ticks old the target may be in the attacker's view, 0 being its current position.
    pub fn ages(&self, round_trip: Option<Duration>, max_ticks: u32) -> RangeInclusive<u32> {
        let Some(round_trip) = round_trip else { return 0..=0 };
        let max_ticks = max_ticks.min(HISTORY_TICKS - 1);
        let age = (round_trip.div_duration_f32(self.tick_length) + self.interpolation_ticks).round() as u32;
        let age = age.min(max_ticks);
        age.saturating_sub(self.tolerance_ticks)..=(age + self.tolerance_ticks).min(max_ticks)
    }
}

#[derive(Clone, Debug, Default)]
pub struct BoxHistory {
    changes: VecDeque<(i64, Aabb)>,
}

impl BoxHistory {
    pub fn record(&mut self, tick: i64, bounds: Aabb) {
        match self.changes.back_mut() {
            Some((_, last)) if *last == bounds => return,
            Some((last_tick, last)) if *last_tick == tick => *last = bounds,
            _ => self.changes.push_back((tick, bounds)),
        }
        while self.changes.get(1).is_some_and(|(next, _)| *next <= tick - i64::from(HISTORY_TICKS)) {
            self.changes.pop_front();
        }
    }

    pub fn at(&self, tick: i64) -> Option<Aabb> {
        self.changes.iter().rev().find(|(changed, _)| *changed <= tick).map(|(_, bounds)| *bounds)
    }

    pub fn clear(&mut self) {
        self.changes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::vanilla;
    use glam::Vec3;

    fn body(x: f32) -> Aabb {
        Aabb::from_feet(Vec3::new(x, 0.0, 0.0), 0.3, 1.8)
    }

    fn ping(millis: u64) -> Option<Duration> {
        Some(Duration::from_millis(millis))
    }

    #[test]
    fn the_view_age_is_the_round_trip_plus_interpolation() {
        let rules = vanilla::rewind_rules();
        assert_eq!(rules.ages(ping(0), 8), 1..=3);
        assert_eq!(rules.ages(ping(200), 8), 5..=7);
    }

    #[test]
    fn the_view_age_never_exceeds_the_cap_or_the_history() {
        let rules = vanilla::rewind_rules();
        assert_eq!(rules.ages(ping(300), 8), 7..=8);
        assert_eq!(rules.ages(ping(60_000), 8), 7..=8);
        assert_eq!(rules.ages(ping(200), 0), 0..=0);
        assert_eq!(*rules.ages(ping(60_000), u32::MAX).end(), HISTORY_TICKS - 1);
    }

    #[test]
    fn an_unknown_round_trip_uses_the_current_position() {
        assert_eq!(vanilla::rewind_rules().ages(None, 8), 0..=0);
    }

    #[test]
    fn a_box_holds_until_the_next_change() {
        let mut history = BoxHistory::default();
        history.record(3, body(1.0));
        history.record(4, body(1.0));
        history.record(6, body(2.0));
        assert_eq!(history.at(2), None);
        assert_eq!(history.at(5), Some(body(1.0)));
        assert_eq!(history.at(6), Some(body(2.0)));
        assert_eq!(history.at(60), Some(body(2.0)));
    }

    #[test]
    fn a_moving_target_keeps_the_whole_window_and_no_more() {
        let mut history = BoxHistory::default();
        for tick in 0..100 {
            history.record(tick, body(tick as f32));
        }
        let oldest = 99 - i64::from(HISTORY_TICKS);
        assert_eq!(history.at(oldest), Some(body(oldest as f32)));
        assert_eq!(history.at(oldest - 1), None);
    }

    #[test]
    fn clearing_forgets_every_box() {
        let mut history = BoxHistory::default();
        history.record(1, body(1.0));
        history.clear();
        assert_eq!(history.at(1), None);
    }
}
