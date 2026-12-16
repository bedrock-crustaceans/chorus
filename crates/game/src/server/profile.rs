use crate::command::context::CommandContext;
use crate::command::report::{Report, Value, duration_text};
use crate::command::style::CommandStyle;
use crate::core::utils::process::process_stats;
use crate::format::{Tone, decimal, megabytes_parts, percent, thousands, usage_tone};
use crate::level::DimensionId;
use crate::level::generator::dimension::GenerationStats;
use crate::level::{Dimension, levels};
use crate::schedule::{Receive, ReceiveStage, TickTimes};
use crate::server::{Server, ServerState};
use crate::{Scheduler, TickClock};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use chorus_core::schedule::{TICK_RATE, TaskInfo};
use std::time::{Duration, Instant};

pub const DEFAULT_PROFILE_SECONDS: u32 = 30;
pub const MAX_PROFILE_SECONDS: u32 = 600;

const MAX_PROFILE_SAMPLES: usize = TICK_RATE as usize * MAX_PROFILE_SECONDS as usize;
const SLOW_PERCENTILES: [(f64, &str); 2] = [(0.95, "95th percentile"), (0.99, "99th percentile")];

pub fn profile_seconds(seconds: u32) -> u32 {
    seconds.clamp(1, MAX_PROFILE_SECONDS)
}

#[derive(Clone, Debug)]
pub struct TickSample {
    pub total: Duration,
    pub phases: Vec<(String, Duration)>,
    pub gap_busy: Duration,
    pub gap_slept: Duration,
}

struct ProfileSession {
    requester: Entity,
    started: Instant,
    ends: Instant,
    first_tick: i64,
    before: Snapshot,
    samples: Vec<TickSample>,
}

pub struct Snapshot {
    tasks: Vec<TaskInfo>,
    generation: Vec<(DimensionId, &'static str, GenerationStats)>,
    memory: Option<(u64, u64)>,
    loaded_chunks: usize,
    cached_chunks: usize,
}

impl Snapshot {
    pub fn take(dimensions: &[&Dimension], scheduler: &Scheduler) -> Self {
        Self {
            tasks: scheduler.tasks(),
            generation: generation_stats(dimensions),
            memory: process_stats().map(|stats| (stats.resident_bytes, stats.virtual_bytes)),
            loaded_chunks: dimensions.iter().map(|dimension| dimension.chunk_count()).sum(),
            cached_chunks: dimensions.iter().map(|dimension| dimension.cached_count()).sum(),
        }
    }
}

#[derive(Resource, Default)]
pub struct TickProfile {
    session: Option<ProfileSession>,
}

impl TickProfile {
    pub fn is_profiling(&self) -> bool {
        self.session.is_some()
    }

    pub fn start(&mut self, requester: Entity, seconds: u32, before: Snapshot, current_tick: i64) {
        let started = Instant::now();
        self.session = Some(ProfileSession {
            requester,
            started,
            ends: started + Duration::from_secs(profile_seconds(seconds) as u64),
            first_tick: current_tick,
            before,
            samples: Vec::new(),
        });
    }

    fn record(mut profile: ResMut<TickProfile>, state: Res<ServerState>, times: Res<TickTimes>, scheduler: Res<Scheduler>) {
        let Some(session) = profile
            .session
            .as_mut()
            .filter(|session| state.tick() > session.first_tick + 1 && session.samples.len() < MAX_PROFILE_SAMPLES)
        else {
            return;
        };

        let phases: Vec<(String, Duration)> = times.phases.iter().map(|(phase, duration)| (format!("{phase:?}"), *duration)).collect();
        let gap = scheduler.last_gap();
        session.samples.push(TickSample {
            total: phases.iter().map(|(_, duration)| *duration).sum(),
            phases,
            gap_busy: gap.duration.saturating_sub(gap.slept),
            gap_slept: gap.slept,
        });
    }

    fn active(profile: Res<TickProfile>) -> bool {
        profile.session.is_some()
    }

    fn due(profile: Res<TickProfile>) -> bool {
        profile.session.as_ref().is_some_and(|session| Instant::now() >= session.ends)
    }
}

pub fn finish_session(world: &mut World) {
    let Some(session) = world.resource_mut::<TickProfile>().session.take() else {
        return;
    };
    let interval = world.resource::<TickClock>().interval;
    let after = Snapshot::take(&levels::dimensions(world), world.resource::<Scheduler>());

    let mut context = CommandContext::new(world, session.requester);
    context.set_style(CommandStyle::Chorus);
    let mut report = context.report();
    report.section("Profile", |report| {
        report.row("Duration", Value::duration(session.started.elapsed()));
        write_samples(report, &session.samples, interval);
        write_task_deltas(report, &session.before.tasks, &after.tasks);
        write_generation(report, &session.before.generation, &after.generation);
        write_memory(report, &session.before, &after);
    });
    context.reply_report(report);
}

fn write_samples(report: &mut Report, samples: &[TickSample], interval: Duration) {
    if samples.is_empty() {
        report.hint("no ticks recorded");
        return;
    }
    let count = samples.len();
    let totals: Vec<Duration> = samples.iter().map(|sample| sample.total).collect();
    let average = mean(&totals);
    let over_budget = totals.iter().filter(|total| **total > interval).count();
    let timed = |duration: Duration| Value::duration(duration).tone(usage_tone(share(duration, interval)));

    report.row("Ticks", Value::count(count).note(format!("{} of the tick budget on average", percent_of(average, interval))));
    report.row("Average", timed(average));
    let mut sorted = totals;
    sorted.sort_unstable();
    for (fraction, label) in SLOW_PERCENTILES {
        report.row(label, timed(sorted[((count as f64 * fraction).ceil() as usize).clamp(1, count) - 1]));
    }
    report.row("Slowest", timed(sorted[count - 1]));
    let over = Value::count(over_budget).note(percent(over_budget, count));
    report.row("Over budget", if over_budget > 0 { over.tone(Tone::Warning) } else { over });

    report.section("Phases", |report| {
        let average_total = average.max(Duration::from_nanos(1));
        for (index, (name, _)) in samples[0].phases.iter().enumerate() {
            let phases: Vec<Duration> = samples.iter().map(|sample| sample.phases.get(index).map_or(Duration::ZERO, |(_, duration)| *duration)).collect();
            let phase_average = mean(&phases);
            let phase_max = phases.iter().copied().max().unwrap_or_default();
            report.row(
                name,
                Value::duration(phase_average).note(format!("{} of the tick, {} max", percent_of(phase_average, average_total), duration_text(phase_max))),
            );
        }
    });

    let busy: Vec<Duration> = samples.iter().map(|sample| sample.gap_busy).collect();
    let slept: Vec<Duration> = samples.iter().map(|sample| sample.gap_slept).collect();
    report.section("Idle gap", |report| {
        report.row("Asleep", Value::duration(mean(&slept)));
        report.row("Running tasks", Value::duration(mean(&busy)));
    });
}

fn write_task_deltas(report: &mut Report, before: &[TaskInfo], after: &[TaskInfo]) {
    let mut deltas: Vec<(&'static str, u64, Duration)> = after
        .iter()
        .map(|task| {
            let start = before.iter().find(|earlier| earlier.name == task.name).map(|earlier| earlier.stats);
            let runs = task.stats.runs - start.map_or(0, |stats| stats.runs);
            let runtime = task.stats.runtime - start.map_or(Duration::ZERO, |stats| stats.runtime);
            (task.name, runs, runtime)
        })
        .filter(|(_, runs, _)| *runs > 0)
        .collect();
    deltas.sort_by_key(|(_, _, runtime)| std::cmp::Reverse(*runtime));
    report.section("Tasks", |report| {
        if deltas.is_empty() {
            report.hint("no tasks ran");
        }
        for (name, runs, runtime) in deltas {
            report.row(name, Value::count(runs as usize).unit("runs").and(Value::duration(runtime)));
        }
    });
}

fn generation_stats(dimensions: &[&Dimension]) -> Vec<(DimensionId, &'static str, GenerationStats)> {
    let mut stats: Vec<(DimensionId, &'static str, GenerationStats)> = dimensions.iter().map(|dimension| (dimension.id(), dimension.name(), dimension.generation_stats())).collect();
    stats.sort_by_key(|(id, name, _)| (*name, id.0));
    stats
}

fn write_memory(report: &mut Report, before: &Snapshot, after: &Snapshot) {
    let Some((resident, virtual_bytes)) = after.memory else { return };
    report.section("Memory", |report| {
        let change = |now: u64, earlier: Option<u64>| {
            earlier.map_or_else(String::new, |earlier| {
                let (amount, unit) = megabytes_parts(now.abs_diff(earlier));
                format!("{}{amount} {unit} during the profile", if now >= earlier { "+" } else { "-" })
            })
        };
        report.row("Resident", Value::bytes(resident).note(change(resident, before.memory.map(|(resident, _)| resident))));
        report.row(
            "Virtual",
            Value::bytes(virtual_bytes).note(change(virtual_bytes, before.memory.map(|(_, virtual_bytes)| virtual_bytes))),
        );
        let loaded = after.loaded_chunks;
        let gained = loaded as i64 - before.loaded_chunks as i64;
        report.row("Loaded chunks", Value::count(loaded).note(format!("{gained:+} during the profile")));
        let cached = after.cached_chunks;
        report.row(
            "Cached chunks",
            Value::count(cached).note(format!("{:+} during the profile", cached as i64 - before.cached_chunks as i64)),
        );
        if loaded > 0 {
            report.row("Resident per chunk", Value::new(thousands((resident / loaded as u64 / 1024) as usize)).unit("KB"));
        }
    });
}

fn write_generation(report: &mut Report, before: &[(DimensionId, &'static str, GenerationStats)], after: &[(DimensionId, &'static str, GenerationStats)]) {
    report.section("Generation", |report| {
        for (id, name, now) in after {
            let earlier = before.iter().find(|(earlier, ..)| earlier == id).map(|(.., stats)| stats);
            report.section(name, |report| {
                let retained: usize = now.retained.iter().map(|(_, count)| count).sum();
                let per_phase: Vec<String> = now.retained.iter().map(|(phase, count)| format!("{} {}", phase.trim_end_matches("Phase"), thousands(*count))).collect();
                report.row("Tasks", Value::count(now.tasks).note(format!("{} finished and waiting", thousands(now.waiting))));
                report.row("Retained", Value::count(retained).note(per_phase.join(", ")));
                report.row("Discarded", Value::count(now.discarded).note("waiting to be freed"));
                let finished = now.completed.saturating_sub(earlier.map_or(0, |stats| stats.completed));
                report.row("Chunks finished", Value::count(finished));
                let ran: Vec<(&'static str, u64)> = now
                    .started
                    .iter()
                    .map(|(phase, count)| {
                        (
                            *phase,
                            count.saturating_sub(earlier.and_then(|stats| stats.started.iter().find(|(earlier, _)| earlier == phase)).map_or(0, |(_, count)| *count)),
                        )
                    })
                    .collect();
                let total: u64 = ran.iter().map(|(_, count)| count).sum();
                let per_phase: Vec<String> = ran.iter().map(|(phase, count)| format!("{} {}", phase.trim_end_matches("Phase"), thousands(*count as usize))).collect();
                report.row("Phases run", Value::count(total as usize).note(per_phase.join(", ")));
            });
        }
    });
}

fn mean(values: &[Duration]) -> Duration {
    values.iter().sum::<Duration>() / values.len().max(1) as u32
}

fn share(value: Duration, whole: Duration) -> f64 {
    value.as_secs_f64() / whole.as_secs_f64().max(f64::EPSILON) * 100.
}

fn percent_of(value: Duration, whole: Duration) -> String {
    format!("{}%", decimal(share(value, whole), 0))
}

pub struct ProfilePlugin;

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TickProfile>();
        app.add_systems(
            Receive,
            (TickProfile::record.run_if(TickProfile::active), finish_session.run_if(TickProfile::due))
                .chain()
                .in_set(ReceiveStage::Start)
                .after(Server::start_tick),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{Dimensions, Tick, configure_phases};

    impl Snapshot {
        fn empty() -> Self {
            Self {
                tasks: Vec::new(),
                generation: Vec::new(),
                memory: None,
                loaded_chunks: 0,
                cached_chunks: 0,
            }
        }
    }

    fn sample(total_ms: u64) -> TickSample {
        TickSample {
            total: Duration::from_millis(total_ms),
            phases: vec![("Receive".into(), Duration::from_millis(total_ms))],
            gap_busy: Duration::from_millis(1),
            gap_slept: Duration::from_millis(10),
        }
    }

    fn profiling_app() -> App {
        let mut app = App::new();
        configure_phases(&mut app);
        app.insert_resource(ServerState::new())
            .init_resource::<Scheduler>()
            .init_resource::<TickClock>()
            .add_plugins(ProfilePlugin);
        app.add_systems(Receive, (|mut state: ResMut<ServerState>| state.advance_tick()).in_set(ReceiveStage::Start).before(TickProfile::record));
        app.add_systems(Dimensions, || std::thread::sleep(Duration::from_millis(5)));
        app
    }

    #[test]
    fn the_duration_is_clamped() {
        assert_eq!(profile_seconds(0), 1);
        assert_eq!(profile_seconds(u32::MAX), MAX_PROFILE_SECONDS);
    }

    #[test]
    fn the_report_counts_ticks_over_budget() {
        let mut report = Report::new(CommandStyle::Chorus);
        write_samples(&mut report, &[sample(10), sample(60)], Duration::from_millis(50));
        let lines = report.into_lines();
        assert!(lines.iter().any(|line| line.contains("Over budget") && line.contains("§61") && line.contains("50%")), "{lines:#?}");
        assert!(lines.iter().any(|line| line.contains("Slowest") && line.contains("60")), "{lines:#?}");
    }

    #[test]
    fn nothing_is_recorded_without_a_session() {
        let mut app = profiling_app();
        app.world_mut().run_schedule(Tick);
        assert!(!app.world().resource::<TickProfile>().is_profiling());
    }

    #[test]
    fn every_tick_is_split_into_phases_that_add_up_to_its_total() {
        let mut app = profiling_app();
        app.world_mut().resource_mut::<TickProfile>().start(Entity::PLACEHOLDER, 60, Snapshot::empty(), 0);

        app.world_mut().run_schedule(Tick);
        app.world_mut().run_schedule(Tick);

        let session = app.world().resource::<TickProfile>().session.as_ref().unwrap();
        assert_eq!(session.samples.len(), 1);
        let sample = &session.samples[0];
        let (_, dimensions) = sample.phases.iter().find(|(name, _)| name == "Dimensions").unwrap();
        assert!(*dimensions >= Duration::from_millis(5), "{dimensions:?}");
        assert_eq!(sample.phases.iter().map(|(_, duration)| *duration).sum::<Duration>(), sample.total);
    }

    #[test]
    fn the_tick_a_session_starts_in_is_not_sampled() {
        let mut app = profiling_app();
        app.world_mut().resource_mut::<TickProfile>().start(Entity::PLACEHOLDER, 60, Snapshot::empty(), 1);

        app.world_mut().run_schedule(Tick);
        app.world_mut().run_schedule(Tick);

        assert!(app.world().resource::<TickProfile>().session.as_ref().unwrap().samples.is_empty());
    }
}
