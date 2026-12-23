use crate::movement::{BlockProperties, InputFlags, MovementInput, MovementMedium, MovementState, Pose, StepPhases, TravelType};
use glam::Vec3;
use std::collections::VecDeque;

const TRACE_LENGTH: usize = 12;
const CONSECUTIVE_WINDOW_TICKS: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepAction {
    Corrected,
    Nudged,
    AcceptedClient,
    KeptServer,
}

#[derive(Clone, Copy, Debug)]
pub struct StepRecord {
    pub tick: u64,
    pub tick_step: i64,
    pub error: Vec3,
    pub client_velocity: Vec3,
    pub server_velocity: Vec3,
    pub client_displacement: Vec3,
    pub server_displacement: Vec3,
    pub medium: MovementMedium,
    pub travel: TravelType,
    pub on_ground: bool,
    pub pose: Pose,
    pub action: StepAction,
}

#[derive(Default, Debug)]
pub struct StepTrace {
    records: VecDeque<StepRecord>,
    corrections: u32,
    consecutive: u32,
    ticks_since_correction: u32,
    last_tick: Option<u64>,
    last_client_feet: Option<Vec3>,
    ticks_since_detail: Option<u32>,
}

impl StepTrace {
    pub fn observe(&mut self, tick: u64, client_feet: Vec3) -> (i64, Vec3) {
        let step = self.last_tick.map_or(1, |last| tick.wrapping_sub(last) as i64);
        let displacement = self.last_client_feet.map_or(Vec3::ZERO, |last| client_feet - last);
        self.last_tick = Some(tick);
        self.last_client_feet = Some(client_feet);
        (step, displacement)
    }

    pub fn record(&mut self, step: StepRecord) {
        if self.records.len() == TRACE_LENGTH {
            self.records.pop_front();
        }
        self.records.push_back(step);
        self.ticks_since_correction = self.ticks_since_correction.saturating_add(1);
        self.ticks_since_detail = self.ticks_since_detail.map(|ticks| ticks.saturating_add(1));
    }

    pub fn detail_due(&mut self) -> bool {
        let due = self.ticks_since_detail.is_none_or(|ticks| ticks > CONSECUTIVE_WINDOW_TICKS);
        if due {
            self.ticks_since_detail = Some(0);
        }
        due
    }

    pub fn note_correction(&mut self) {
        self.corrections += 1;
        self.consecutive = if self.ticks_since_correction <= CONSECUTIVE_WINDOW_TICKS { self.consecutive + 1 } else { 1 };
        self.ticks_since_correction = 0;
    }

    pub fn corrections(&self) -> u32 {
        self.corrections
    }

    pub fn consecutive(&self) -> u32 {
        self.consecutive
    }

    pub fn ticks_since_correction(&self) -> u32 {
        self.ticks_since_correction
    }

    pub fn records(&self) -> impl Iterator<Item = &StepRecord> {
        self.records.iter()
    }
}

pub struct CorrectionReport<'a> {
    pub label: &'static str,
    pub tick: u64,
    pub client_feet: Vec3,
    pub server_feet: Vec3,
    pub velocity_before: Vec3,
    pub velocity_after: Vec3,
    pub phases: StepPhases,
    pub on_ground_before: bool,
    pub medium: MovementMedium,
    pub state: &'a MovementState,
    pub input: &'a MovementInput,
    pub feet_cell: BlockProperties,
    pub below_cell: BlockProperties,
    pub client_position_fits: bool,
    pub server_position_fits: bool,
    pub threshold: f32,
    pub cooldown: u32,
    pub trace: &'a StepTrace,
}

fn vector(value: Vec3) -> String {
    format!("({:.3}, {:.3}, {:.3})", value.x, value.y, value.z)
}

fn horizontal(value: Vec3) -> f32 {
    value.x.hypot(value.z)
}

fn cell(properties: &BlockProperties) -> String {
    format!(
        "friction={:.2} climbable={} liquid={:?} slowdown={} bounciness={:.2}",
        properties.friction,
        properties.climbable,
        properties.liquid,
        vector(properties.slowdown.unwrap_or(Vec3::ONE)),
        properties.bounciness
    )
}

fn active_flags(flags: &InputFlags) -> String {
    let all = [
        ("jumping", flags.jumping),
        ("jump_held", flags.jump_held),
        ("sneaking", flags.sneaking),
        ("sprinting", flags.sprinting),
        ("start_sprinting", flags.start_sprinting),
        ("stop_sprinting", flags.stop_sprinting),
        ("sneak_down", flags.sneak_down),
        ("start_flying", flags.start_flying),
        ("stop_flying", flags.stop_flying),
        ("ascend", flags.ascend),
        ("ascend_slow", flags.ascend_slow),
        ("descend", flags.descend),
        ("descend_slow", flags.descend_slow),
        ("start_gliding", flags.start_gliding),
        ("stop_gliding", flags.stop_gliding),
        ("start_swimming", flags.start_swimming),
        ("stop_swimming", flags.stop_swimming),
        ("start_crawling", flags.start_crawling),
        ("stop_crawling", flags.stop_crawling),
    ];
    let active: Vec<&str> = all.into_iter().filter(|(_, set)| *set).map(|(name, _)| name).collect();
    active.join(",")
}

impl CorrectionReport<'_> {
    pub fn summary(&self) -> String {
        let error = self.server_feet - self.client_feet;
        format!(
            "{} #{} tick={} travel={:?} error={:.3} (horizontal {:.3} y={:+.3}) client_feet={} server_feet={} in a row={} cooldown={}",
            self.label,
            self.trace.corrections(),
            self.tick,
            self.phases.travel,
            error.length(),
            horizontal(error),
            error.y,
            vector(self.client_feet),
            vector(self.server_feet),
            self.trace.consecutive(),
            self.cooldown
        )
    }

    pub fn lines(&self) -> Vec<String> {
        let error = self.server_feet - self.client_feet;
        let client_velocity = self.input.delta;
        let last = self.trace.records().last();
        let client_displacement = last.map_or(Vec3::ZERO, |record| record.client_displacement);
        let server_displacement = last.map_or(Vec3::ZERO, |record| record.server_displacement);
        let tick_step = last.map_or(1, |record| record.tick_step);
        let ratio = |server: f32, client: f32| if client > 1e-4 { format!("{:.2}", server / client) } else { "n/a".to_owned() };
        let state = self.state;
        let input = self.input;

        let mut lines = vec![
            format!(
                "{} #{} tick={} error={:.3} (x={:+.3} y={:+.3} z={:+.3} horizontal={:.3}, squared threshold {:.2}) client_feet={} server_feet={}",
                self.label,
                self.trace.corrections(),
                self.tick,
                error.length(),
                error.x,
                error.y,
                error.z,
                horizontal(error),
                self.threshold,
                vector(self.client_feet),
                vector(self.server_feet)
            ),
            format!(
                "  motion: input_tick_step={} client_displacement={} (horizontal {:.3}) server_displacement={} (horizontal {:.3}) displacement ratio={} vertical diff={:+.3}",
                tick_step,
                vector(client_displacement),
                horizontal(client_displacement),
                vector(server_displacement),
                horizontal(server_displacement),
                ratio(horizontal(server_displacement), horizontal(client_displacement)),
                server_displacement.y - client_displacement.y
            ),
            format!(
                "  velocity: client_reported={} (horizontal {:.3}) server_after={} (horizontal {:.3}) velocity ratio={} server_before={}",
                vector(client_velocity),
                horizontal(client_velocity),
                vector(self.velocity_after),
                horizontal(self.velocity_after),
                ratio(horizontal(self.velocity_after), horizontal(client_velocity)),
                vector(self.velocity_before)
            ),
            format!(
                "  phases: travel={:?} start={} after_input={} after_pre_move={} requested={} moved={} after_collision={} after_post_move={}",
                self.phases.travel,
                vector(self.phases.start),
                vector(self.phases.after_input),
                vector(self.phases.after_pre_move),
                vector(self.phases.requested),
                vector(self.phases.moved),
                vector(self.phases.after_collision),
                vector(self.phases.after_post_move)
            ),
            format!(
                "  state: medium={:?} pose={:?} on_ground {} -> {} horizontal_collision={} sprint={} sneak={} swim={} glide={} crawl={} fly={} may_fly={} creative={} no_clip={} jump_delay={}",
                self.medium,
                state.pose,
                self.on_ground_before,
                state.on_ground,
                state.horizontal_collision,
                state.sprinting,
                state.sneaking,
                state.swimming,
                state.gliding,
                state.crawling,
                state.flying,
                state.may_fly,
                state.creative,
                state.no_clip,
                state.jump_delay
            ),
            format!(
                "  input: move=({:.2}, {:.2}) rotation=({:.1}, {:.1}) flags=[{}] attributes speed={:.3} jump={:.3} dimensions height={:.2} eye={:.2}",
                input.move_vector.x,
                input.move_vector.y,
                input.rotation.x,
                input.rotation.y,
                active_flags(&input.flags),
                state.attributes.speed,
                state.attributes.jump_strength,
                state.dimensions.height,
                state.dimensions.eye_height
            ),
            format!(
                "  world: feet_cell[{}] below_cell[{}] client_position_fits={} server_position_fits={}",
                cell(&self.feet_cell),
                cell(&self.below_cell),
                self.client_position_fits,
                self.server_position_fits
            ),
            format!(
                "  history: correction {} overall, {} in a row, {} ticks since the previous one, cooldown {} ticks",
                self.trace.corrections(),
                self.trace.consecutive(),
                self.trace.ticks_since_correction(),
                self.cooldown
            ),
        ];
        for record in self.trace.records() {
            lines.push(format!(
                "  tick {} step={} error_h={:.3} error_y={:+.3} client_move_h={:.3} server_move_h={:.3} client_move_y={:+.3} server_move_y={:+.3} medium={:?} travel={:?} ground={} pose={:?} action={:?}",
                record.tick,
                record.tick_step,
                horizontal(record.error),
                record.error.y,
                horizontal(record.client_displacement),
                horizontal(record.server_displacement),
                record.client_displacement.y,
                record.server_displacement.y,
                record.medium,
                record.travel,
                record.on_ground,
                record.pose,
                record.action
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_tick_jumps_do_not_overflow_the_step() {
        let mut trace = StepTrace::default();
        trace.observe(1, Vec3::ZERO);
        trace.observe(1 << 63, Vec3::ZERO);
        trace.observe(u64::MAX, Vec3::ZERO);
        assert_eq!(trace.observe(2, Vec3::ZERO).0, 3);
    }

    fn record(tick: u64, error_x: f32) -> StepRecord {
        StepRecord {
            tick,
            tick_step: 1,
            error: Vec3::new(error_x, 0.0, 0.0),
            client_velocity: Vec3::new(0.2, 0.0, 0.0),
            server_velocity: Vec3::new(0.26, 0.0, 0.0),
            client_displacement: Vec3::new(0.2, 0.0, 0.0),
            server_displacement: Vec3::new(0.26, 0.0, 0.0),
            medium: MovementMedium::Ground,
            travel: TravelType::Ground,
            on_ground: true,
            pose: Pose::Standing,
            action: StepAction::KeptServer,
        }
    }

    #[test]
    fn the_trace_keeps_only_the_latest_records() {
        let mut trace = StepTrace::default();
        for tick in 0..30 {
            trace.record(record(tick, 0.0));
        }
        let ticks: Vec<u64> = trace.records().map(|record| record.tick).collect();
        assert_eq!(ticks.len(), TRACE_LENGTH);
        assert_eq!(ticks.first(), Some(&18));
        assert_eq!(ticks.last(), Some(&29));
    }

    #[test]
    fn corrections_close_together_count_as_consecutive() {
        let mut trace = StepTrace::default();
        trace.record(record(0, 0.6));
        trace.note_correction();
        for tick in 1..4 {
            trace.record(record(tick, 0.6));
        }
        trace.note_correction();
        assert_eq!((trace.corrections(), trace.consecutive()), (2, 2));
        for tick in 4..30 {
            trace.record(record(tick, 0.0));
        }
        trace.note_correction();
        assert_eq!((trace.corrections(), trace.consecutive()), (3, 1));
        assert_eq!(trace.ticks_since_correction(), 0);
    }

    #[test]
    fn the_report_shows_the_speed_ratio_and_the_history() {
        let mut trace = StepTrace::default();
        trace.record(record(7, 0.62));
        trace.note_correction();
        let state = MovementState::default();
        let input = MovementInput {
            delta: Vec3::new(0.2, 0.0, 0.0),
            ..MovementInput::default()
        };
        let report = CorrectionReport {
            label: "correction",
            tick: 7,
            client_feet: Vec3::ZERO,
            server_feet: Vec3::new(0.62, 0.0, 0.0),
            velocity_before: Vec3::ZERO,
            velocity_after: Vec3::new(0.26, 0.0, 0.0),
            phases: StepPhases::default(),
            on_ground_before: true,
            medium: MovementMedium::Ground,
            state: &state,
            input: &input,
            feet_cell: BlockProperties::with_friction(0.6),
            below_cell: BlockProperties::with_friction(0.6),
            client_position_fits: true,
            server_position_fits: true,
            threshold: 0.5,
            cooldown: 0,
            trace: &trace,
        };
        let lines = report.lines();
        assert!(lines[0].starts_with("correction #1 tick=7 error=0.620"));
        assert!(lines[1].contains("displacement ratio=1.30"));
        assert!(lines[2].contains("velocity ratio=1.30"));
        assert!(lines.iter().any(|line| line.contains("tick 7 step=1 error_h=0.620")));
        assert!(lines.iter().any(|line| line.contains("client_position_fits=true")));
    }

    #[test]
    fn the_full_detail_is_due_once_per_streak() {
        let mut trace = StepTrace::default();
        assert!(trace.detail_due());
        for tick in 0..5 {
            trace.record(record(tick, 0.6));
            assert!(!trace.detail_due());
        }
        for tick in 5..20 {
            trace.record(record(tick, 0.6));
        }
        assert!(trace.detail_due());
    }

    #[test]
    fn the_summary_is_a_single_compact_line() {
        let mut trace = StepTrace::default();
        trace.record(record(7, 0.62));
        trace.note_correction();
        let state = MovementState::default();
        let input = MovementInput::default();
        let report = CorrectionReport {
            label: "correction suppressed by cooldown",
            tick: 7,
            client_feet: Vec3::ZERO,
            server_feet: Vec3::new(0.62, 0.0, 0.0),
            velocity_before: Vec3::ZERO,
            velocity_after: Vec3::ZERO,
            phases: StepPhases::default(),
            on_ground_before: true,
            medium: MovementMedium::Ground,
            state: &state,
            input: &input,
            feet_cell: BlockProperties::with_friction(0.6),
            below_cell: BlockProperties::with_friction(0.6),
            client_position_fits: true,
            server_position_fits: true,
            threshold: 0.5,
            cooldown: 3,
            trace: &trace,
        };
        let summary = report.summary();
        assert!(!summary.contains('\n'));
        assert!(summary.starts_with("correction suppressed by cooldown #1 tick=7 travel=Air error=0.620"));
        assert!(summary.len() < report.lines()[0].len() + 40);
    }

    #[test]
    #[ignore]
    fn building_the_full_report_costs() {
        let mut trace = StepTrace::default();
        for tick in 0..12 {
            trace.record(record(tick, 0.62));
        }
        trace.note_correction();
        let state = MovementState::default();
        let input = MovementInput::default();
        let report = CorrectionReport {
            label: "correction",
            tick: 7,
            client_feet: Vec3::ZERO,
            server_feet: Vec3::new(0.62, 0.0, 0.0),
            velocity_before: Vec3::ZERO,
            velocity_after: Vec3::ZERO,
            phases: StepPhases::default(),
            on_ground_before: true,
            medium: MovementMedium::Ground,
            state: &state,
            input: &input,
            feet_cell: BlockProperties::with_friction(0.6),
            below_cell: BlockProperties::with_friction(0.6),
            client_position_fits: true,
            server_position_fits: true,
            threshold: 0.5,
            cooldown: 0,
            trace: &trace,
        };
        let runs = 20_000;
        let started = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(report.lines());
        }
        println!("full report: {:?} per build", started.elapsed() / runs);
        let started = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(report.summary());
        }
        println!("summary: {:?} per build", started.elapsed() / runs);
    }
}
