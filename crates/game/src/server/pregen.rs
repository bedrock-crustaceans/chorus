use crate::level::DimensionId;
use crate::level::world_state::WorldState;
use crate::level::{DimensionAccessMut, DimensionsMut, Level, Levels};
use bevy_ecs::prelude::{Commands, Query, ResMut, Resource};
use indicatif::ProgressBar;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tracing::{info, warn};

const BAR_TEMPLATE: &str = "{prefix:.dim} {bar:40.green/black} {percent:>3}% {human_pos}/{human_len} chunks {per_sec:.dim} {eta:.dim}";
const MAX_IN_FLIGHT: usize = 512;
const REPORT_INTERVAL: Duration = Duration::from_secs(5);
const STALL_TICKS: u32 = 100;
const MAX_PENDING_WRITES: usize = 50_000;
pub const MAX_CHUNKS: usize = 4_000_000;

#[derive(Resource)]
pub struct Pregen {
    dimension: DimensionId,
    queue: Vec<(i32, i32)>,
    in_flight: HashSet<(i32, i32)>,
    total: usize,
    done: usize,
    started: Instant,
    last_report: Instant,
    reported_done: usize,
    recent_rate: Option<f64>,
    stalled_ticks: u32,
    bar: ProgressBar,
}

impl Pregen {
    pub fn new(dimension: DimensionId, (min_x, min_z): (i32, i32), (max_x, max_z): (i32, i32)) -> Self {
        let center = ((min_x + max_x) as f64 / 2.0, (min_z + max_z) as f64 / 2.0);
        let mut queue: Vec<(i32, i32)> = (min_x..=max_x).flat_map(|x| (min_z..=max_z).map(move |z| (x, z))).collect();
        let distance = |&(x, z): &(i32, i32)| (x as f64 - center.0).powi(2) + (z as f64 - center.1).powi(2);
        queue.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
        let now = Instant::now();
        let bar = crate::console::progress_bar(queue.len() as u64, BAR_TEMPLATE);
        bar.set_prefix("pregenerating");
        Self {
            dimension,
            total: queue.len(),
            queue,
            in_flight: HashSet::new(),
            done: 0,
            started: now,
            last_report: now,
            reported_done: 0,
            recent_rate: None,
            stalled_ticks: 0,
            bar,
        }
    }

    pub fn chunk_count(width: i64, depth: i64) -> usize {
        usize::try_from(width.max(0) * depth.max(0)).unwrap_or(usize::MAX)
    }

    pub fn progress(&self) -> String {
        let rate = self.recent_rate.unwrap_or_else(|| {
            let elapsed = self.started.elapsed().as_secs_f64();
            if elapsed > 0.0 { self.done as f64 / elapsed } else { 0.0 }
        });
        let remaining = self.total - self.done;
        let eta = if rate > 0.0 {
            format!(", about {} left", format_duration(remaining as f64 / rate))
        } else {
            String::new()
        };
        format!(
            "{}/{} chunks ({:.1}%), {:.0} chunks/s{eta}",
            self.done,
            self.total,
            self.done as f64 * 100.0 / self.total.max(1) as f64,
            rate
        )
    }

    pub fn run(mut commands: Commands, pregen: Option<ResMut<Pregen>>, mut level: DimensionsMut, levels: Levels, saved: Query<(&Level, &WorldState)>) {
        let Some(mut pregen) = pregen else { return };
        let _tag = tracing::info_span!("pregen").entered();
        let writes_backed_up = levels.default().storage().is_some_and(|storage| storage.pending_writes() > MAX_PENDING_WRITES);
        if writes_backed_up && let Some(storage) = levels.default().storage() {
            storage.schedule_flush();
        }
        let Some(dimension) = level.dimension_mut(pregen.dimension) else {
            warn!("stopping, dimension {} is gone", pregen.dimension);
            commands.remove_resource::<Pregen>();
            return;
        };

        let before = pregen.done;
        let finished: Vec<(i32, i32)> = pregen.in_flight.iter().copied().filter(|&(x, z)| dimension.get_chunk(x, z).is_some()).collect();
        for position in finished {
            pregen.in_flight.remove(&position);
            pregen.done += 1;
        }

        while !writes_backed_up && pregen.in_flight.len() < MAX_IN_FLIGHT {
            let Some((x, z)) = pregen.queue.pop() else { break };
            if dimension.get_chunk(x, z).is_some() {
                dimension.persist_chunk(x, z);
                pregen.done += 1;
                continue;
            }
            dimension.persist_chunk(x, z);
            pregen.in_flight.insert((x, z));
        }

        if pregen.done == before && !pregen.in_flight.is_empty() && !writes_backed_up {
            pregen.stalled_ticks += 1;
            if pregen.stalled_ticks >= STALL_TICKS {
                pregen.stalled_ticks = 0;
                let positions: Vec<(i32, i32)> = pregen.in_flight.iter().copied().collect();
                for (x, z) in positions {
                    dimension.persist_chunk(x, z);
                }
            }
        } else {
            pregen.stalled_ticks = 0;
        }

        let done = pregen.done as u64;
        pregen.bar.set_position(done);

        if pregen.done >= pregen.total {
            pregen.bar.finish_and_clear();
            level.iter_mut().for_each(|dimension| {
                dimension.save();
            });
            saved.iter().for_each(|(level, state)| level.save_level_data(state));
            info!("finished: {} chunks in {}", pregen.total, format_duration(pregen.started.elapsed().as_secs_f64()));
            commands.remove_resource::<Pregen>();
            return;
        }

        let window = pregen.last_report.elapsed();
        if window >= REPORT_INTERVAL {
            pregen.recent_rate = Some((pregen.done - pregen.reported_done) as f64 / window.as_secs_f64());
            pregen.reported_done = pregen.done;
            pregen.last_report = Instant::now();
            if pregen.bar.is_hidden() {
                info!("{}", pregen.progress());
            }
        }
    }
}

fn format_duration(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
}
