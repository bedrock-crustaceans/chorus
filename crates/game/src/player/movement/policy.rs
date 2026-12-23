use glam::Vec3;

const DIVERGENCE_EPSILON_SQ: f32 = 1.0e-7;
const EXTERNAL_CORRECTION_TICKS: u64 = 21;
const PERSUASION_DIVISOR: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorrectionPolicy {
    pub threshold_sq: f32,
    pub min_delay: u64,
    pub max_divergence: u8,
    pub strict: bool,
}

impl CorrectionPolicy {
    pub fn persuasion(&self) -> f32 {
        self.threshold_sq / PERSUASION_DIVISOR
    }

    pub fn acceptance_sq(&self) -> f32 {
        let persuasion = self.persuasion();
        persuasion * persuasion
    }

    pub fn judge(&self, history: &mut CorrectionHistory, tick: u64, server: Vec3, client: Vec3) -> Verdict {
        history.tick = tick;
        if history.last_correction.is_some_and(|last| tick.checked_sub(last).is_some_and(|elapsed| elapsed <= self.min_delay)) {
            return history.hold();
        }
        let difference = client - server;
        let distance_sq = difference.length_squared();
        if (history.divergence >= self.max_divergence && distance_sq > DIVERGENCE_EPSILON_SQ) || distance_sq > self.threshold_sq {
            return history.send(tick);
        }
        if history
            .last_external
            .is_some_and(|last| tick.checked_sub(last).is_some_and(|elapsed| elapsed < EXTERNAL_CORRECTION_TICKS))
        {
            return history.hold();
        }
        if distance_sq >= self.acceptance_sq() {
            if self.strict {
                return history.send(tick);
            }
            let persuasion = self.persuasion();
            if persuasion > 0.0 && distance_sq > DIVERGENCE_EPSILON_SQ {
                let distance = distance_sq.sqrt();
                history.divergence = history.divergence.saturating_add(1);
                return Verdict::Nudge(server + difference * (persuasion.min(distance) / distance));
            }
            return history.hold();
        }
        history.divergence = 0;
        Verdict::Accept(client)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CorrectionHistory {
    pub tick: u64,
    pub last_correction: Option<u64>,
    pub last_external: Option<u64>,
    pub divergence: u8,
}

impl CorrectionHistory {
    pub fn note_external(&mut self) {
        self.last_external = Some(self.tick);
    }

    pub fn ticks_until_allowed(&self, tick: u64, policy: &CorrectionPolicy) -> u64 {
        self.last_correction
            .filter(|last| *last <= tick)
            .map_or(0, |last| last.saturating_add(policy.min_delay + 1).saturating_sub(tick))
    }

    fn hold(&mut self) -> Verdict {
        self.divergence = 0;
        Verdict::Hold
    }

    fn send(&mut self, tick: u64) -> Verdict {
        self.last_correction = Some(tick);
        self.divergence = 0;
        Verdict::Send
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Hold,
    Send,
    Nudge(Vec3),
    Accept(Vec3),
}

impl Verdict {
    pub fn target(self) -> Option<Vec3> {
        match self {
            Verdict::Nudge(target) | Verdict::Accept(target) => Some(target),
            Verdict::Hold | Verdict::Send => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: CorrectionPolicy = CorrectionPolicy {
        threshold_sq: 0.5,
        min_delay: 5,
        max_divergence: 10,
        strict: false,
    };

    fn judge(history: &mut CorrectionHistory, tick: u64, offset: Vec3) -> Verdict {
        POLICY.judge(history, tick, Vec3::ZERO, offset)
    }

    #[test]
    fn a_tiny_difference_takes_the_client_position() {
        let mut history = CorrectionHistory::default();
        assert_eq!(judge(&mut history, 1, Vec3::new(0.004, 0.0, 0.0)), Verdict::Accept(Vec3::new(0.004, 0.0, 0.0)));
    }

    #[test]
    fn a_small_difference_is_nudged_by_the_persuasion_distance() {
        let mut history = CorrectionHistory::default();
        let Verdict::Nudge(target) = judge(&mut history, 1, Vec3::new(0.3, 0.0, 0.4)) else {
            panic!("expected a nudge");
        };
        assert!((target - Vec3::new(0.003, 0.0, 0.004)).length() < 1e-6);
        assert_eq!(history.divergence, 1);
    }

    #[test]
    fn the_threshold_is_on_the_squared_distance() {
        let mut history = CorrectionHistory::default();
        assert!(matches!(judge(&mut history, 1, Vec3::new(0.7, 0.0, 0.0)), Verdict::Nudge(_)));
        assert_eq!(judge(&mut history, 2, Vec3::new(0.71, 0.0, 0.0)), Verdict::Send);
    }

    #[test]
    fn corrections_wait_out_the_minimum_delay() {
        let mut history = CorrectionHistory::default();
        assert_eq!(judge(&mut history, 10, Vec3::X), Verdict::Send);
        for tick in 11..=15 {
            assert_eq!(judge(&mut history, tick, Vec3::X), Verdict::Hold);
        }
        assert_eq!(judge(&mut history, 16, Vec3::X), Verdict::Send);
    }

    #[test]
    fn a_client_tick_reset_does_not_disable_corrections() {
        let mut history = CorrectionHistory::default();
        assert_eq!(judge(&mut history, 5000, Vec3::X), Verdict::Send);
        assert_eq!(judge(&mut history, 3, Vec3::X), Verdict::Send);
        history.note_external();
        history.last_external = Some(5000);
        assert!(matches!(judge(&mut history, 20, Vec3::new(0.1, 0.0, 0.0)), Verdict::Nudge(_)));
    }

    #[test]
    fn extreme_client_ticks_do_not_overflow() {
        let mut history = CorrectionHistory::default();
        assert_eq!(judge(&mut history, u64::MAX, Vec3::X), Verdict::Send);
        assert_eq!(history.ticks_until_allowed(u64::MAX, &POLICY), 0);
        assert_eq!(judge(&mut history, 1, Vec3::X), Verdict::Send);
    }

    #[test]
    fn a_long_divergence_is_corrected() {
        let mut history = CorrectionHistory::default();
        for tick in 1..=10 {
            assert!(matches!(judge(&mut history, tick, Vec3::new(0.1, 0.0, 0.0)), Verdict::Nudge(_)));
        }
        assert_eq!(judge(&mut history, 11, Vec3::new(0.1, 0.0, 0.0)), Verdict::Send);
    }

    #[test]
    fn small_differences_wait_after_an_external_correction() {
        let mut history = CorrectionHistory {
            tick: 100,
            ..CorrectionHistory::default()
        };
        history.note_external();
        assert_eq!(judge(&mut history, 120, Vec3::new(0.1, 0.0, 0.0)), Verdict::Hold);
        assert_eq!(judge(&mut history, 120, Vec3::X), Verdict::Send);
        assert!(matches!(judge(&mut history, 127, Vec3::new(0.1, 0.0, 0.0)), Verdict::Nudge(_)));
    }

    #[test]
    fn every_hold_restarts_the_divergence_count() {
        let mut history = CorrectionHistory::default();
        for tick in 1..=9 {
            assert!(matches!(judge(&mut history, tick, Vec3::new(0.1, 0.0, 0.0)), Verdict::Nudge(_)));
        }
        assert_eq!(history.divergence, 9);
        history.last_correction = Some(9);
        assert_eq!(judge(&mut history, 10, Vec3::new(0.1, 0.0, 0.0)), Verdict::Hold);
        assert_eq!(history.divergence, 0);

        history.divergence = 9;
        history.last_correction = None;
        history.last_external = Some(10);
        assert_eq!(judge(&mut history, 11, Vec3::new(0.1, 0.0, 0.0)), Verdict::Hold);
        assert_eq!(history.divergence, 0);

        let unpersuaded = CorrectionPolicy { threshold_sq: 0.0, ..POLICY };
        history.last_external = None;
        history.divergence = 9;
        assert_eq!(unpersuaded.judge(&mut history, 40, Vec3::ZERO, Vec3::ZERO), Verdict::Hold);
        assert_eq!(history.divergence, 0);
    }

    #[test]
    fn strict_mode_corrects_instead_of_nudging() {
        let policy = CorrectionPolicy { strict: true, ..POLICY };
        let mut history = CorrectionHistory::default();
        assert_eq!(policy.judge(&mut history, 1, Vec3::ZERO, Vec3::new(0.1, 0.0, 0.0)), Verdict::Send);
    }
}
