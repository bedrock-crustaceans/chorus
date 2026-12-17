pub mod blob_cache;
pub mod net;

use crate::block_edit::BlockBreaking;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::block_entity::{StoredBlockEntities, stored_block_entities};
use crate::level::chunk::Chunk;
use crate::level::generator::dimension::{ChunkEvent, Dimension};
use crate::level::{DimensionAccessMut, DimensionsMut};
use crate::player::chunk_view::ChunkView;
use crate::protocol::version::CANONICAL_PALETTE_VERSION;
use bevy_ecs::change_detection::ResMut;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::prelude::{Entity, Local, Query, Resource, SystemSet, World};
use bevy_ecs::system::SystemState;
use bevy_tasks::AsyncComputeTaskPool;
use chorus_core::schedule::Scheduler;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};
use tracing::debug;

pub trait ChunkPayload: Any + Send + Sync {
    fn source(&self) -> &Arc<Chunk>;
    fn byte_len(&self) -> usize;
    fn as_any(&self) -> &dyn Any;
}

pub type SharedPayload = Arc<dyn ChunkPayload>;
pub type ChunkBuilder = fn(Arc<Chunk>) -> SharedPayload;

pub type ChunkKey = (DimensionId, i32, i32);

type PayloadKey = (ChunkKey, u32);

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
    pub in_flight: usize,
    pub ready: usize,
    pub queued: usize,
    pub sent: usize,
}

#[derive(Resource)]
pub struct ChunkPipeline {
    build: ChunkBuilder,
    sender: Sender<(PayloadKey, SharedPayload)>,
    receiver: Receiver<(PayloadKey, SharedPayload)>,
    in_flight: HashSet<PayloadKey>,
    ready: HashMap<PayloadKey, SharedPayload>,
    by_source: HashMap<usize, Weak<dyn ChunkPayload>>,
}

impl ChunkPipeline {
    pub fn new(build: ChunkBuilder) -> Self {
        let (sender, receiver) = unbounded();
        Self {
            build,
            sender,
            receiver,
            in_flight: HashSet::new(),
            ready: HashMap::new(),
            by_source: HashMap::new(),
        }
    }

    fn store(&mut self, key: PayloadKey, payload: SharedPayload) {
        self.by_source.insert(Arc::as_ptr(payload.source()) as usize, Arc::downgrade(&payload));
        self.ready.insert(key, payload);
    }

    fn built_from(&self, chunk: &Arc<Chunk>) -> Option<SharedPayload> {
        self.by_source
            .get(&(Arc::as_ptr(chunk) as usize))
            .and_then(Weak::upgrade)
            .filter(|payload| Arc::ptr_eq(payload.source(), chunk))
    }

    pub fn collect(&mut self) {
        while let Ok((key, payload)) = self.receiver.try_recv() {
            self.in_flight.remove(&key);
            self.store(key, payload);
        }
    }

    pub fn is_building(&self) -> bool {
        self.receiver.len() < self.in_flight.len()
    }

    pub fn request(&mut self, chunk_key: ChunkKey, chunk: Arc<Chunk>) {
        let key = (chunk_key, CANONICAL_PALETTE_VERSION);
        if self.ready.contains_key(&key) || self.in_flight.contains(&key) {
            return;
        }
        if let Some(payload) = self.built_from(&chunk) {
            self.ready.insert(key, payload);
            return;
        }
        let build = self.build;
        let pool = AsyncComputeTaskPool::get();
        if pool.thread_num() == 0 {
            self.store(key, build(chunk));
            return;
        }
        self.in_flight.insert(key);
        let sender = self.sender.clone();
        pool.spawn(async move {
            let _ = sender.send((key, build(chunk)));
        })
        .detach();
    }

    pub fn payload(&self, key: ChunkKey, palette_version: u32) -> Option<SharedPayload> {
        self.ready.get(&(key, palette_version)).cloned()
    }

    pub fn has_ready(&self) -> bool {
        !self.ready.is_empty()
    }

    pub fn view_stats(&self, view: &ChunkView, dimension: Option<&Dimension>) -> ViewStats {
        let Some(center) = view.center else { return ViewStats::default() };
        let mut stats = ViewStats::default();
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
        for &(x, z) in &view.pending {
            let key = ((view.dimension, x, z), CANONICAL_PALETTE_VERSION);
            stats.in_flight += self.in_flight.contains(&key) as usize;
            stats.ready += self.ready.contains_key(&key) as usize;
        }
        stats.queued = view.pending.len();
        stats
    }

    fn current(&self, key: &ChunkKey, dimension: &Dimension) -> bool {
        self.ready
            .get(&(*key, CANONICAL_PALETTE_VERSION))
            .is_some_and(|payload| dimension.holds_chunk(key.1, key.2, payload.source()))
    }

    fn retain_wanted(&mut self, wanted: &HashSet<ChunkKey>) {
        self.ready.retain(|(key, _), _| wanted.contains(key));
        self.by_source.retain(|_, payload| payload.strong_count() > 0);
    }

    pub fn plan_delivery(&mut self, view: &ChunkView, dimension: &Dimension, limit: usize) -> Vec<(i32, i32)> {
        let dimension_id = view.dimension;
        let selection = take_ready(&view.pending, limit, |(x, z)| self.current(&(dimension_id, x, z), dimension));

        let mut lookahead = limit;
        for &(x, z) in view.pending.iter().take(SCAN_WINDOW) {
            if lookahead == 0 {
                break;
            }
            let key = (dimension_id, x, z);
            if self.current(&key, dimension) || self.in_flight.contains(&(key, CANONICAL_PALETTE_VERSION)) {
                lookahead -= 1;
                continue;
            }
            self.ready.remove(&(key, CANONICAL_PALETTE_VERSION));
            if let Some(chunk) = dimension.chunk_handle(x, z) {
                self.request(key, chunk);
                lookahead -= 1;
            }
        }
        selection
    }
}

pub fn update_chunk_order(
    mut query: Query<(Entity, &Transform, &mut ChunkView, &mut BlockBreaking, &DimensionId)>,
    mut level: DimensionsMut,
    mut switched: MessageWriter<DimensionSwitched>,
    mut changed: MessageWriter<ViewChanged>,
) {
    let mut left_view: HashMap<DimensionId, Vec<(i32, i32)>> = HashMap::new();
    for (entity, transform, mut view, mut breaking, dimension) in query.iter_mut() {
        if view.dimension != *dimension {
            breaking.current = None;
            abandon_view(&mut view, *dimension, &mut left_view);
            switched.write(DimensionSwitched { entity, world: *dimension });
        }

        if view.radius == 0 {
            continue;
        }

        let center = (transform.position.x.floor() as i32 >> 4, transform.position.z.floor() as i32 >> 4);
        if view.center == Some(center) {
            continue;
        }

        view.center = Some(center);

        let radius = view.load_radius();
        let mut wanted: Vec<(i32, i32)> = Vec::new();

        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx * dx + dz * dz > radius * radius {
                    continue;
                }

                wanted.push((center.0 + dx, center.1 + dz));
            }
        }

        wanted.sort_unstable_by_key(|&(x, z)| (x - center.0).pow(2) + (z - center.1).pow(2));

        let in_view: HashSet<(i32, i32)> = wanted.iter().copied().collect();
        view.sent.retain(|position| in_view.contains(position));
        let keep_radius = radius + UNLOAD_MARGIN;
        let kept = |&(x, z): &(i32, i32)| (x - center.0).pow(2) + (z - center.1).pow(2) <= keep_radius * keep_radius;
        let left = view.requested.iter().copied().filter(|position| !kept(position));
        left_view.entry(view.dimension).or_default().extend(left);
        view.requested.retain(kept);

        let pending: VecDeque<(i32, i32)> = wanted.into_iter().filter(|position| !view.sent.contains(position)).collect();
        view.pending = pending;

        changed.write(ViewChanged { entity });
    }

    for (id, mut positions) in left_view {
        positions.retain(|position| query.iter().all(|(_, _, view, _, _)| view.dimension != id || !view.requested.contains(position)));
        if let Some(dimension) = level.dimension_mut(id)
            && !positions.is_empty()
        {
            dimension.cancel_chunks(&positions);
        }
    }
}

fn abandon_view(view: &mut ChunkView, target: DimensionId, abandoned: &mut HashMap<DimensionId, Vec<(i32, i32)>>) {
    let requested = std::mem::take(&mut view.requested);
    abandoned.entry(view.dimension).or_default().extend(requested);
    view.sent.clear();
    view.pending.clear();
    view.center = None;
    view.dimension = target;
    view.switches += 1;
}

const UNLOAD_MARGIN: i32 = 2;
const MAX_NEW_REQUESTS_PER_TICK: usize = 256;
const MAX_OUTSTANDING_REQUESTS: usize = 128;
pub const SCAN_WINDOW: usize = MAX_OUTSTANDING_REQUESTS * 2;
const UNLOAD_INTERVAL_TICKS: u32 = 20;
const UNLOAD_BACKLOG_INTERVAL_TICKS: u32 = 2;
const MAX_SAVES_PER_UNLOAD: usize = 64;

#[derive(Default)]
struct DimensionUnload {
    cursor: u64,
    regions: Vec<((i32, i32), i32)>,
    candidates: HashSet<(i32, i32)>,
    backlog: bool,
}

#[derive(Default)]
pub struct UnloadState {
    ticks: u32,
    dimensions: HashMap<DimensionId, DimensionUnload>,
}

fn inside_regions(regions: &[((i32, i32), i32)], x: i32, z: i32) -> bool {
    regions.iter().any(|&((center_x, center_z), radius)| (x - center_x).pow(2) + (z - center_z).pow(2) <= radius * radius)
}

type UnloadParams<'w, 's> = (Query<'w, 's, &'static ChunkView>, DimensionsMut<'w, 's>);

struct DueUnload {
    id: DimensionId,
    entity: Entity,
    regions: Vec<((i32, i32), i32)>,
    leaving: HashSet<(i32, i32)>,
}

pub fn unload_distant_chunks(world: &mut World, params: &mut SystemState<UnloadParams>, mut state: Local<UnloadState>) {
    state.ticks = state.ticks.wrapping_add(1);
    let ticks = state.ticks;
    let mut due = Vec::new();
    {
        let Ok((views, mut level)) = params.get_mut(world) else { return };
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

            let regions: Vec<((i32, i32), i32)> = views
                .iter()
                .filter(|view| view.dimension == id)
                .filter_map(|view| Some((view.center?, view.radius + UNLOAD_MARGIN)))
                .collect();
            if regions != tracked.regions {
                for &((center_x, center_z), radius) in tracked.regions.iter().filter(|region| !regions.contains(region)) {
                    let overlapping: Vec<((i32, i32), i32)> = regions
                        .iter()
                        .copied()
                        .filter(|&((x, z), other)| (x - center_x).abs() <= radius + other && (z - center_z).abs() <= radius + other)
                        .collect();
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            let position = (center_x + dx, center_z + dz);
                            if dx * dx + dz * dz <= radius * radius && !inside_regions(&overlapping, position.0, position.1) && dimension.get_chunk(position.0, position.1).is_some() {
                                tracked.candidates.insert(position);
                            }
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
    let Ok((_, mut level)) = params.get_mut(world) else { return };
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

pub fn request_view_chunks(mut query: Query<&mut ChunkView>, mut level: DimensionsMut, mut pipeline: ResMut<ChunkPipeline>, mut scheduler: ResMut<Scheduler>) {
    let mut focus: HashMap<DimensionId, (Vec<(i32, i32)>, i32)> = HashMap::new();
    let mut to_request: HashMap<DimensionId, Vec<(i32, i32)>> = HashMap::new();

    for mut view in query.iter_mut() {
        let Some(center) = view.center else { continue };

        let (centers, radius) = focus.entry(view.dimension).or_default();
        centers.push(center);
        *radius = (*radius).max(view.load_radius());

        let room = MAX_OUTSTANDING_REQUESTS.saturating_sub(view.requested.len()).min(MAX_NEW_REQUESTS_PER_TICK);
        let mut new_requests = Vec::new();
        for &(x, z) in view.pending.iter().take(SCAN_WINDOW) {
            if new_requests.len() >= room {
                break;
            }

            if (x - center.0).pow(2) + (z - center.1).pow(2) <= view.load_radius().pow(2) && !view.requested.contains(&(x, z)) {
                new_requests.push((x, z));
            }
        }
        view.requested.extend(new_requests.iter().copied());
        to_request.entry(view.dimension).or_default().extend(new_requests);
    }

    for (id, (centers, radius)) in focus {
        if let Some(dimension) = level.dimension_mut(id) {
            dimension.set_focus(&centers, radius);
        }
    }

    for (id, positions) in to_request {
        if let Some(dimension) = level.dimension_mut(id) {
            dimension.request_chunks(&positions);
        }
    }

    if pipeline.has_ready() {
        let wanted: HashSet<ChunkKey> = query
            .iter()
            .flat_map(|view| {
                let dimension_id = view.dimension;
                view.requested.iter().map(move |&(x, z)| (dimension_id, x, z))
            })
            .collect();
        pipeline.retain_wanted(&wanted);
    }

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

    use bevy_tasks::TaskPool;
    use std::time::{Duration, Instant};

    struct TestPayload {
        source: Arc<Chunk>,
    }

    impl ChunkPayload for TestPayload {
        fn source(&self) -> &Arc<Chunk> {
            &self.source
        }

        fn byte_len(&self) -> usize {
            1
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn build_test_payload(chunk: Arc<Chunk>) -> SharedPayload {
        Arc::new(TestPayload { source: chunk })
    }

    fn pipeline() -> ChunkPipeline {
        ChunkPipeline::new(build_test_payload)
    }

    fn small_chunk() -> Arc<Chunk> {
        Arc::new(Chunk::new(0, 0, -4, 24, 0, 1))
    }

    fn wait_for_ready(pipeline: &mut ChunkPipeline, key: ChunkKey) {
        let start = Instant::now();
        while !pipeline.ready.contains_key(&(key, CANONICAL_PALETTE_VERSION)) {
            pipeline.collect();
            assert!(start.elapsed() < Duration::from_secs(20), "the payload never arrived");
            std::thread::yield_now();
        }
    }

    #[test]
    fn take_ready_only_looks_at_the_scan_window() {
        let pending: VecDeque<(i32, i32)> = (0..SCAN_WINDOW as i32 + 10).map(|x| (x, 0)).collect();
        let ready = take_ready(&pending, usize::MAX, |_| true);
        assert_eq!(ready.len(), SCAN_WINDOW);
    }

    #[test]
    fn a_requested_chunk_is_built_on_the_pool_and_collected() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut pipeline = pipeline();
        let chunk = small_chunk();
        pipeline.request((DimensionId(0), 0, 0), chunk.clone());
        assert!(pipeline.in_flight.contains(&((DimensionId(0), 0, 0), CANONICAL_PALETTE_VERSION)) || pipeline.ready.contains_key(&((DimensionId(0), 0, 0), CANONICAL_PALETTE_VERSION)));
        wait_for_ready(&mut pipeline, (DimensionId(0), 0, 0));
        assert!(pipeline.in_flight.is_empty());
        assert!(Arc::ptr_eq(pipeline.ready[&((DimensionId(0), 0, 0), CANONICAL_PALETTE_VERSION)].source(), &chunk));
    }

    #[test]
    fn worlds_holding_the_same_chunk_share_its_payload() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut pipeline = pipeline();
        let chunk = small_chunk();
        pipeline.request((DimensionId(1000), 2, 2), chunk.clone());
        wait_for_ready(&mut pipeline, (DimensionId(1000), 2, 2));
        pipeline.request((DimensionId(1001), 2, 2), chunk);
        let payload = |world| pipeline.ready[&((DimensionId(world), 2, 2), CANONICAL_PALETTE_VERSION)].clone();
        assert!(Arc::ptr_eq(&payload(1000), &payload(1001)));
    }

    #[test]
    fn requesting_a_chunk_twice_builds_one_payload() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut pipeline = pipeline();
        let chunk = small_chunk();
        pipeline.request((DimensionId(0), 1, 1), chunk.clone());
        pipeline.request((DimensionId(0), 1, 1), chunk.clone());
        assert!(pipeline.in_flight.len() <= 1);
        wait_for_ready(&mut pipeline, (DimensionId(0), 1, 1));
        let first = pipeline.ready[&((DimensionId(0), 1, 1), CANONICAL_PALETTE_VERSION)].clone();
        pipeline.request((DimensionId(0), 1, 1), chunk);
        assert!(Arc::ptr_eq(&first, &pipeline.ready[&((DimensionId(0), 1, 1), CANONICAL_PALETTE_VERSION)]));
        assert!(pipeline.in_flight.is_empty());
    }

    #[test]
    fn payloads_nobody_wants_any_more_are_dropped() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut pipeline = pipeline();
        for key in [(DimensionId(0), 2, 2), (DimensionId(0), 3, 3)] {
            pipeline.request(key, small_chunk());
            wait_for_ready(&mut pipeline, key);
        }
        pipeline.retain_wanted(&HashSet::from([(DimensionId(0), 3, 3)]));
        assert!(!pipeline.ready.contains_key(&((DimensionId(0), 2, 2), CANONICAL_PALETTE_VERSION)));
        assert!(pipeline.ready.contains_key(&((DimensionId(0), 3, 3), CANONICAL_PALETTE_VERSION)));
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
        let stats = pipeline().view_stats(&view, None);
        assert_eq!(stats.radius, 7.0);
        assert_eq!(stats.sent_radius, 5.0);
        assert_eq!(stats.generated_radius, 0.0);
        view.sent.insert((3, 4));
        assert_eq!(pipeline().view_stats(&view, None).sent_radius, 7.0);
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
            requested: HashSet::from([(0, 0), (1, 0), (2, 0)]),
            ..Default::default()
        };
        view.commit_sent(&[(0, 0), (1, 0)]);
        assert_eq!(view.pending.iter().copied().collect::<Vec<_>>(), vec![(2, 0), (3, 0), (4, 0)]);
        assert_eq!(view.requested, HashSet::from([(2, 0)]));
        assert_eq!(view.sent, HashSet::from([(0, 0), (1, 0)]));
    }

    #[test]
    fn chunks_unload_once_no_view_keeps_them() {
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
        world.spawn((dimension, InLevel(level)));
        let view = world
            .spawn(ChunkView {
                dimension: dimension_id,
                radius: 1,
                center: Some((0, 0)),
                ..Default::default()
            })
            .id();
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
        world.get_mut::<ChunkView>(view).unwrap().center = Some((8, 0));
        run_interval(&mut world);
        assert_eq!(loaded(&world), (5..=11).collect::<Vec<_>>());
    }

    #[test]
    fn a_generated_chunk_is_planned_once_its_payload_is_ready() {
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
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        let dimension_id = dimension.id();

        let mut view = ChunkView {
            dimension: dimension_id,
            radius: 1,
            center: Some((0, 0)),
            pending: VecDeque::from([(0, 0)]),
            ..Default::default()
        };
        let mut pipeline = pipeline();
        assert!(pipeline.plan_delivery(&view, &dimension, 4).is_empty());
        wait_for_ready(&mut pipeline, (dimension_id, 0, 0));
        let planned = pipeline.plan_delivery(&view, &dimension, 4);
        assert_eq!(planned, vec![(0, 0)]);
        view.commit_sent(&planned);
        assert!(view.pending.is_empty());
        assert!(view.sent.contains(&(0, 0)));
    }
}
