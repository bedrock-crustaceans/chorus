pub mod blob_cache;
pub mod loader;
pub mod net;

use crate::block_edit::{BlockBreakAborted, BlockBreaking};
use crate::core::config::LevelConfig;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::block_entity::{StoredBlockEntities, stored_block_entities};
use crate::level::generator::dimension::{ChunkEvent, Dimension};
use crate::level::{DimensionAccessMut, Dimensions, DimensionsMut};
use crate::player::chunk_view::{ChunkView, ViewLoader};
use bevy_ecs::change_detection::{Res, ResMut};
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::prelude::{ChildOf, Children, Commands, Entity, Has, Local, Query, SystemSet, With, World};
use bevy_ecs::system::SystemState;
use chorus_core::schedule::Scheduler;
use glam::IVec2;
use loader::{ChunkArea, ChunkLoader, ChunkLoaders, LoaderOf, Ticking, kept_areas};
use std::collections::{HashMap, HashSet, VecDeque};
use tracing::debug;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChunkStage {
    Order,
    Notify,
    Request,
    Unload,
    Respond,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ViewChanged {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct DimensionSwitched {
    pub entity: Entity,
    pub world: DimensionId,
}

#[derive(Default, Clone, Copy)]
pub struct ViewStats {
    pub radius: f32,
    pub generated_radius: f32,
    pub sent_radius: f32,
    pub wanted: usize,
    pub generated: usize,
    pub ready: usize,
    pub queued: usize,
    pub sent: usize,
}

impl ViewStats {
    pub fn of(view: &ChunkView, dimension: Option<&Dimension>) -> Self {
        let Some(center) = view.center else { return Self::default() };
        let mut stats = Self::default();
        let (mut nearest_ungenerated, mut nearest_unsent) = (i32::MAX, i32::MAX);
        let load_radius = view.load_radius();
        for dx in -load_radius..=load_radius {
            for dz in -load_radius..=load_radius {
                let distance = dx * dx + dz * dz;
                if distance > load_radius * load_radius {
                    continue;
                }
                let position = (center.0 + dx, center.1 + dz);
                stats.wanted += 1;
                if dimension.is_some_and(|dimension| dimension.get_chunk(position.0, position.1).is_some()) {
                    stats.generated += 1;
                } else {
                    nearest_ungenerated = nearest_ungenerated.min(distance);
                }
                if view.sent.contains(&position) {
                    stats.sent += 1;
                } else {
                    nearest_unsent = nearest_unsent.min(distance);
                }
            }
        }
        let covered = |nearest_missing: i32| if nearest_missing == i32::MAX { load_radius as f32 } else { (nearest_missing as f32).sqrt() };
        stats.radius = load_radius as f32;
        stats.generated_radius = covered(nearest_ungenerated);
        stats.sent_radius = covered(nearest_unsent);
        stats.ready = dimension.map_or(0, |dimension| view.pending.iter().filter(|&&(x, z)| dimension.get_chunk(x, z).is_some()).count());
        stats.queued = view.pending.len();
        stats
    }
}

pub fn update_chunk_order(
    mut query: Query<(Entity, &Transform, &mut ChunkView, &mut BlockBreaking, &DimensionId, Option<&Children>)>,
    level: Dimensions,
    config: Res<LevelConfig>,
    view_loaders: Query<(&ChunkLoader, &LoaderOf, Has<Ticking>), With<ViewLoader>>,
    mut switched: MessageWriter<DimensionSwitched>,
    mut changed: MessageWriter<ViewChanged>,
    mut aborted: MessageWriter<BlockBreakAborted>,
    mut commands: Commands,
) {
    for (entity, transform, mut view, mut breaking, dimension, children) in query.iter_mut() {
        if view.dimension != *dimension {
            if let Some(handler) = breaking.current.take() {
                aborted.write(BlockBreakAborted {
                    entity,
                    dimension: view.dimension,
                    position: handler.position(),
                    sequence: None,
                });
            }
            abandon_view(&mut view, *dimension);
            switched.write(DimensionSwitched { entity, world: *dimension });
        }

        if view.radius == 0 {
            continue;
        }

        let center = IVec2::new(transform.position.x.floor() as i32 >> 4, transform.position.z.floor() as i32 >> 4);
        let loaded = ChunkArea::circle(center, view.load_radius());
        let ticked = (config.tick_distance > 0).then(|| ChunkArea::diamond(center, config.tick_distance));
        let dimension = level.entity(view.dimension);
        for (ticks, area) in [(false, Some(loaded)), (true, ticked)] {
            let existing = children.and_then(|children| {
                children.iter().find_map(|&child| {
                    let (loader, of, ticking) = view_loaders.get(child).ok()?;
                    (ticking == ticks).then_some((child, loader.0, of.0))
                })
            });
            match (dimension.zip(area), existing) {
                (Some((dimension, area)), Some((loader, held, of))) if of == dimension => {
                    if held != area {
                        commands.entity(loader).insert(ChunkLoader(area));
                    }
                }
                (Some((dimension, area)), Some((loader, ..))) => {
                    commands.entity(loader).insert((ChunkLoader(area), LoaderOf(dimension)));
                }
                (Some((dimension, area)), None) if ticks => {
                    commands.spawn((ChunkLoader(area), LoaderOf(dimension), ViewLoader, Ticking, ChildOf(entity)));
                }
                (Some((dimension, area)), None) => {
                    commands.spawn((ChunkLoader(area), LoaderOf(dimension), ViewLoader, ChildOf(entity)));
                }
                (None, Some((loader, ..))) => {
                    commands.entity(loader).despawn();
                }
                (None, None) => {}
            }
        }

        if view.center == Some((center.x, center.y)) {
            continue;
        }
        view.center = Some((center.x, center.y));

        let mut wanted: Vec<(i32, i32)> = loaded.chunks().map(|chunk| (chunk.x, chunk.y)).collect();
        wanted.sort_unstable_by_key(|&(x, z)| (x - center.x).pow(2) + (z - center.y).pow(2));

        let in_view: HashSet<(i32, i32)> = wanted.iter().copied().collect();
        view.sent.retain(|position| in_view.contains(position));
        let pending: VecDeque<(i32, i32)> = wanted.into_iter().filter(|position| !view.sent.contains(position)).collect();
        view.pending = pending;

        changed.write(ViewChanged { entity });
    }
}

fn abandon_view(view: &mut ChunkView, target: DimensionId) {
    view.sent.clear();
    view.pending.clear();
    view.center = None;
    view.dimension = target;
    view.switches += 1;
}

const MAX_NEW_REQUESTS_PER_TICK: usize = 256;
const MAX_OUTSTANDING_REQUESTS: usize = 128;
pub const SCAN_WINDOW: usize = MAX_OUTSTANDING_REQUESTS * 2;
pub(crate) const UNLOAD_INTERVAL_TICKS: u32 = 20;
const UNLOAD_BACKLOG_INTERVAL_TICKS: u32 = 2;
const MAX_SAVES_PER_UNLOAD: usize = 64;

#[derive(Default)]
struct DimensionUnload {
    cursor: u64,
    regions: Vec<ChunkArea>,
    candidates: HashSet<(i32, i32)>,
    backlog: bool,
}

#[derive(Default)]
pub struct UnloadState {
    ticks: u32,
    dimensions: HashMap<DimensionId, DimensionUnload>,
}

fn inside_regions(regions: &[ChunkArea], x: i32, z: i32) -> bool {
    regions.iter().any(|region| region.contains(IVec2::new(x, z)))
}

type UnloadParams<'w, 's> = (Query<'w, 's, &'static ChunkLoaders>, Query<'w, 's, (&'static ChunkLoader, Has<Ticking>)>, DimensionsMut<'w, 's>);

struct DueUnload {
    id: DimensionId,
    entity: Entity,
    regions: Vec<ChunkArea>,
    leaving: HashSet<(i32, i32)>,
}

pub fn unload_distant_chunks(world: &mut World, params: &mut SystemState<UnloadParams>, mut state: Local<UnloadState>) {
    state.ticks = state.ticks.wrapping_add(1);
    let ticks = state.ticks;
    let mut due = Vec::new();
    {
        let Ok((members, loaders, mut level)) = params.get_mut(world) else { return };
        let mut ids: Vec<DimensionId> = level.iter().map(Dimension::id).collect();
        ids.sort();
        for id in ids {
            let Some(entity) = level.entity(id) else { continue };
            let Some(dimension) = level.dimension_mut(id) else { continue };
            let tracked = state.dimensions.entry(id).or_default();

            let end = dimension.chunk_event_cursor();
            match dimension.chunk_events_since(tracked.cursor) {
                Some(events) => {
                    for event in events {
                        if let ChunkEvent::Loaded(x, z) = *event {
                            tracked.candidates.insert((x, z));
                        }
                    }
                }
                None => tracked.candidates.extend(dimension.loaded_chunks().map(|(position, _)| position)),
            }
            tracked.cursor = end;

            let regions = kept_areas(members.get(entity).ok(), &loaders);
            if regions != tracked.regions {
                for gone in tracked.regions.iter().filter(|region| !regions.contains(region)) {
                    let overlapping: Vec<ChunkArea> = regions.iter().copied().filter(|region| region.overlaps(gone)).collect();
                    for chunk in gone.chunks() {
                        if !inside_regions(&overlapping, chunk.x, chunk.y) && dimension.get_chunk(chunk.x, chunk.y).is_some() {
                            tracked.candidates.insert((chunk.x, chunk.y));
                        }
                    }
                }
                tracked.regions = regions;
            }

            let interval = if tracked.backlog { UNLOAD_BACKLOG_INTERVAL_TICKS } else { UNLOAD_INTERVAL_TICKS };
            if tracked.candidates.is_empty() || !ticks.is_multiple_of(interval) {
                continue;
            }
            let regions = std::mem::take(&mut tracked.regions);
            let leaving = tracked.candidates.iter().copied().filter(|&(x, z)| !inside_regions(&regions, x, z)).collect();
            due.push(DueUnload { id, entity, regions, leaving });
        }
    }
    let stored: Vec<StoredBlockEntities> = due.iter().map(|due| stored_block_entities(world, due.entity, |chunk| due.leaving.contains(&chunk))).collect();
    let Ok((_, _, mut level)) = params.get_mut(world) else { return };
    for (DueUnload { id, regions, .. }, mut stored) in due.into_iter().zip(stored) {
        let tracked = state.dimensions.entry(id).or_default();
        let Some(dimension) = level.dimension_mut(id) else {
            tracked.regions = regions;
            continue;
        };
        let report = dimension.unload_candidates(&mut tracked.candidates, |x, z| inside_regions(&regions, x, z), MAX_SAVES_PER_UNLOAD, &mut stored);
        tracked.regions = regions;
        tracked.backlog = report.remaining > 0;
        if report.unloaded > 0 {
            debug!("unloaded {} chunks no player is near in {}", report.unloaded, dimension.name());
        }
    }
}

pub fn queue_chunk_sends(mut scheduler: ResMut<Scheduler>) {
    scheduler.wake::<ChunkSendTask>();
}

pub struct ChunkSendTask;

pub fn take_ready(pending: &VecDeque<(i32, i32)>, limit: usize, is_ready: impl Fn((i32, i32)) -> bool) -> Vec<(i32, i32)> {
    let mut taken = Vec::new();
    for &position in pending.iter().take(SCAN_WINDOW) {
        if taken.len() >= limit {
            break;
        }
        if is_ready(position) {
            taken.push(position);
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{DefaultLevel, Dimension, InLevel, Level, levels};

    use crate::level::chunk::Chunk;
    use bevy_tasks::{AsyncComputeTaskPool, TaskPool};
    use std::sync::Arc;

    #[test]
    fn take_ready_only_looks_at_the_scan_window() {
        let pending: VecDeque<(i32, i32)> = (0..SCAN_WINDOW as i32 + 10).map(|x| (x, 0)).collect();
        let ready = take_ready(&pending, usize::MAX, |_| true);
        assert_eq!(ready.len(), SCAN_WINDOW);
    }

    #[test]
    fn the_sent_radius_stops_at_the_nearest_chunk_that_has_not_been_sent() {
        let mut view = ChunkView {
            radius: 6,
            center: Some((0, 0)),
            ..Default::default()
        };
        for x in -7..=7 {
            for z in -7..=7 {
                if x * x + z * z <= 49 && (x, z) != (3, 4) {
                    view.sent.insert((x, z));
                }
            }
        }
        let stats = ViewStats::of(&view, None);
        assert_eq!(stats.radius, 7.0);
        assert_eq!(stats.sent_radius, 5.0);
        assert_eq!(stats.generated_radius, 0.0);
        view.sent.insert((3, 4));
        assert_eq!(ViewStats::of(&view, None).sent_radius, 7.0);
    }

    #[test]
    fn take_ready_keeps_queue_order_and_stops_at_limit() {
        let pending: VecDeque<(i32, i32)> = (0..10).map(|x| (x, 0)).collect();
        let taken = take_ready(&pending, 3, |(x, _)| x % 2 == 1);
        assert_eq!(taken, vec![(1, 0), (3, 0), (5, 0)]);
    }

    #[test]
    fn take_ready_skips_unready_and_handles_short_queues() {
        let pending: VecDeque<(i32, i32)> = (0..4).map(|x| (x, 1)).collect();
        assert!(take_ready(&pending, 8, |_| false).is_empty());
        assert_eq!(take_ready(&pending, 8, |_| true).len(), 4);
        assert!(take_ready(&pending, 0, |_| true).is_empty());
    }

    #[test]
    fn committing_a_delivery_moves_positions_from_pending_to_sent() {
        let mut view = ChunkView {
            radius: 4,
            pending: (0..5).map(|x| (x, 0)).collect(),
            ..Default::default()
        };
        view.commit_sent(&[(0, 0), (1, 0)]);
        assert_eq!(view.pending.iter().copied().collect::<Vec<_>>(), vec![(2, 0), (3, 0), (4, 0)]);
        assert_eq!(view.sent, HashSet::from([(0, 0), (1, 0)]));
    }

    #[test]
    fn chunks_unload_once_no_loader_keeps_them() {
        use crate::level::dimension_type::DimensionType;
        use crate::worldgen::flat::{FlatGenerator, FlatLayer};
        use bevy_ecs::world::World;

        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer { block_id: 1, height: 4 }],
                biome: 1,
                air_id: 0,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let dimension_id = dimension.id();
        for x in 0..12 {
            dimension.insert_chunk(x, 0, Arc::new(Chunk::new(x, 0, 0, 1, 0, 1)));
        }
        let mut world = World::new();
        let level = {
            let level = world.spawn(Level::in_memory("unload_test", 0)).id();
            world.insert_resource(DefaultLevel(level));
            level
        };
        let dimension = world.spawn((dimension, InLevel(level))).id();
        let loader = world.spawn((ChunkLoader(ChunkArea::circle(IVec2::ZERO, 2)), LoaderOf(dimension))).id();
        let system = world.register_system(unload_distant_chunks);
        let loaded = |world: &World| -> Vec<i32> {
            let mut loaded: Vec<i32> = levels::dimension(world, dimension_id).unwrap().loaded_chunks().map(|((x, _), _)| x).collect();
            loaded.sort_unstable();
            loaded
        };
        let run_interval = |world: &mut World| {
            for _ in 0..UNLOAD_INTERVAL_TICKS {
                world.run_system(system).unwrap();
            }
        };

        run_interval(&mut world);
        assert_eq!(loaded(&world), vec![0, 1, 2, 3]);

        for x in 0..12 {
            levels::dimension_mut(&mut world, dimension_id).unwrap().insert_chunk(x, 0, Arc::new(Chunk::new(x, 0, 0, 1, 0, 1)));
        }
        world.entity_mut(loader).insert(ChunkLoader(ChunkArea::circle(IVec2::new(8, 0), 2)));
        run_interval(&mut world);
        assert_eq!(loaded(&world), (5..=11).collect::<Vec<_>>());
    }

    #[test]
    fn a_waiting_chunk_is_ready_to_send_once_it_is_generated() {
        use crate::level::dimension_type::DimensionType;
        use crate::worldgen::flat::{FlatGenerator, FlatLayer};

        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer { block_id: 1, height: 4 }],
                biome: 1,
                air_id: 0,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let dimension_id = dimension.id();

        let mut view = ChunkView {
            dimension: dimension_id,
            radius: 1,
            center: Some((0, 0)),
            pending: VecDeque::from([(0, 0)]),
            ..Default::default()
        };
        assert_eq!(ViewStats::of(&view, Some(&dimension)).ready, 0);
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        assert_eq!(ViewStats::of(&view, Some(&dimension)).ready, 1);
        let ready = take_ready(&view.pending, 4, |(x, z)| dimension.get_chunk(x, z).is_some());
        assert_eq!(ready, vec![(0, 0)]);
        view.commit_sent(&ready);
        assert!(view.pending.is_empty());
        assert!(view.sent.contains(&(0, 0)));
    }
}
