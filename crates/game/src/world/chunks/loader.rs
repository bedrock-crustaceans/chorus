use super::{MAX_NEW_REQUESTS_PER_TICK, MAX_OUTSTANDING_REQUESTS, SCAN_WINDOW};
use crate::actor::storage::ActorLoadQueue;
use crate::level::block_entity::BlockEntityIndex;
use crate::level::generator::dimension::Dimension;
use crate::level::tick::{TickRegion, tick_offsets};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Local, Query, Res};
use bevy_math::IRect;
use glam::IVec2;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkArea {
    Rect(IRect),
    Circle { center: IVec2, radius: i32 },
    Diamond { center: IVec2, radius: i32 },
}

impl ChunkArea {
    pub fn around(chunk: IVec2, radius: i32) -> Self {
        Self::Rect(IRect::from_center_half_size(chunk, IVec2::splat(radius.max(0))))
    }

    pub fn circle(center: IVec2, radius: i32) -> Self {
        Self::Circle { center, radius: radius.max(0) }
    }

    pub fn diamond(center: IVec2, radius: i32) -> Self {
        Self::Diamond { center, radius: radius.max(0) }
    }

    pub fn center(&self) -> IVec2 {
        match *self {
            Self::Rect(rect) => (rect.min + rect.max) / 2,
            Self::Circle { center, .. } | Self::Diamond { center, .. } => center,
        }
    }

    pub fn grown(&self, by: i32) -> Self {
        match *self {
            Self::Rect(rect) => Self::Rect(rect.inflate(by)),
            Self::Circle { center, radius } => Self::circle(center, radius + by),
            Self::Diamond { center, radius } => Self::diamond(center, radius + by),
        }
    }

    pub fn contains(&self, chunk: IVec2) -> bool {
        match *self {
            Self::Rect(rect) => rect.contains(chunk),
            Self::Circle { center, radius } => (chunk - center).length_squared() <= radius * radius,
            Self::Diamond { center, radius } => {
                let offset = (chunk - center).abs();
                offset.max_element() <= radius && offset.element_sum() <= radius + 1
            }
        }
    }

    pub fn bounds(&self) -> IRect {
        match *self {
            Self::Rect(rect) => rect,
            Self::Circle { center, radius } | Self::Diamond { center, radius } => IRect::from_center_half_size(center, IVec2::splat(radius)),
        }
    }

    pub fn overlaps(&self, other: &ChunkArea) -> bool {
        let (a, b) = (self.bounds(), other.bounds());
        a.min.cmple(b.max).all() && b.min.cmple(a.max).all()
    }

    pub fn radius(&self) -> i32 {
        match *self {
            Self::Rect(rect) => ((rect.max - rect.min).max_element() + 1) / 2,
            Self::Circle { radius, .. } | Self::Diamond { radius, .. } => radius,
        }
    }

    pub fn chunk_count(&self) -> usize {
        match *self {
            Self::Rect(rect) => ((rect.width() + 1) * (rect.height() + 1)).max(0) as usize,
            Self::Circle { radius, .. } => (-radius..=radius).map(|dx| 2 * ((radius * radius - dx * dx) as f64).sqrt() as usize + 1).sum(),
            Self::Diamond { radius, .. } => (-radius..=radius).map(|dx| 2 * (radius + 1 - dx.abs()).min(radius) as usize + 1).sum(),
        }
    }

    pub fn chunks(&self) -> impl Iterator<Item = IVec2> + '_ {
        let bounds = self.bounds();
        (bounds.min.x..=bounds.max.x)
            .flat_map(move |x| (bounds.min.y..=bounds.max.y).map(move |z| IVec2::new(x, z)))
            .filter(|chunk| self.contains(*chunk))
    }

    pub fn tick_region(&self) -> TickRegion {
        let center = self.center();
        let offsets = match *self {
            Self::Diamond { radius, .. } => tick_offsets(radius),
            _ => self.chunks().map(|chunk| (chunk.x - center.x, chunk.y - center.y)).collect(),
        };
        ((center.x, center.y), offsets)
    }
}

pub const KEEP_MARGIN: i32 = 1;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(LoaderRequests)]
pub struct ChunkLoader(pub ChunkArea);

impl ChunkLoader {
    pub fn loaded_area(&self, ticks: bool) -> ChunkArea {
        if ticks { self.0.grown(1) } else { self.0 }
    }

    pub fn kept_area(&self, ticks: bool) -> ChunkArea {
        self.loaded_area(ticks).grown(KEEP_MARGIN)
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticking;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = ChunkLoaders)]
pub struct LoaderOf(pub Entity);

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = LoaderOf, linked_spawn)]
pub struct ChunkLoaders(Vec<Entity>);

impl ChunkLoaders {
    pub fn entities(&self) -> &[Entity] {
        &self.0
    }
}

#[derive(Component, Debug, Default)]
pub struct LoaderRequests {
    planned: Option<ChunkArea>,
    missing: VecDeque<IVec2>,
    requested: HashSet<IVec2>,
}

impl LoaderRequests {
    fn plan(&mut self, area: ChunkArea, dimension: &Dimension) {
        if self.planned == Some(area) {
            return;
        }
        let center = area.center();
        let mut missing: Vec<IVec2> = area.chunks().filter(|chunk| !is_loaded(dimension, *chunk)).collect();
        missing.sort_unstable_by_key(|chunk| (*chunk - center).length_squared());
        self.missing = missing.into();
        let kept = area.grown(KEEP_MARGIN);
        self.requested.retain(|chunk| kept.contains(*chunk));
        self.planned = Some(area);
    }

    fn next(&mut self, dimension: &Dimension) -> Vec<(i32, i32)> {
        self.requested.retain(|chunk| !is_loaded(dimension, *chunk));
        self.missing.retain(|chunk| !is_loaded(dimension, *chunk));
        let room = MAX_OUTSTANDING_REQUESTS.saturating_sub(self.requested.len()).min(MAX_NEW_REQUESTS_PER_TICK);
        let fresh: Vec<IVec2> = self.missing.iter().take(SCAN_WINDOW).filter(|chunk| !self.requested.contains(chunk)).take(room).copied().collect();
        self.requested.extend(fresh.iter().copied());
        fresh.into_iter().map(|chunk| (chunk.x, chunk.y)).collect()
    }
}

fn is_loaded(dimension: &Dimension, chunk: IVec2) -> bool {
    dimension.get_chunk(chunk.x, chunk.y).is_some()
}

type LoaderItem = (Entity, &'static ChunkLoader, &'static LoaderOf, Has<Ticking>, &'static mut LoaderRequests);

pub fn request_loader_chunks(mut dimensions: Query<(Entity, &mut Dimension, Option<&ChunkLoaders>)>, mut loaders: Query<LoaderItem>, mut seen: Local<HashMap<Entity, (Entity, ChunkArea)>>) {
    let mut released: HashMap<Entity, Vec<IVec2>> = HashMap::new();
    for (loader, &(dimension, kept)) in seen.iter() {
        let now = loaders
            .get(*loader)
            .ok()
            .filter(|(_, _, of, ..)| of.0 == dimension)
            .map(|(_, loader, _, ticks, _)| loader.kept_area(ticks));
        if now != Some(kept) {
            released.entry(dimension).or_default().extend(kept.chunks().filter(|chunk| now.is_none_or(|now| !now.contains(*chunk))));
        }
    }
    seen.clear();
    seen.extend(loaders.iter().map(|(entity, loader, of, ticks, _)| (entity, (of.0, loader.kept_area(ticks)))));

    for (entity, mut dimension, members) in &mut dimensions {
        let members = members.map_or(&[][..], ChunkLoaders::entities);
        if let Some(chunks) = released.remove(&entity) {
            let kept: Vec<ChunkArea> = members
                .iter()
                .filter_map(|member| loaders.get(*member).ok())
                .map(|(_, loader, _, ticks, _)| loader.kept_area(ticks))
                .collect();
            let cancelled: Vec<(i32, i32)> = chunks
                .into_iter()
                .filter(|chunk| !is_loaded(&dimension, *chunk) && !kept.iter().any(|area| area.contains(*chunk)))
                .map(|chunk| (chunk.x, chunk.y))
                .collect();
            if !cancelled.is_empty() {
                dimension.cancel_chunks(&cancelled);
            }
        }

        let mut focus = Focus::default();
        let mut wanted = Vec::new();
        for &member in members {
            let Ok((_, loader, _, ticks, mut requests)) = loaders.get_mut(member) else { continue };
            let area = loader.loaded_area(ticks);
            focus.add(area);
            requests.plan(area, &dimension);
            wanted.extend(requests.next(&dimension));
        }
        if !focus.centers.is_empty() {
            dimension.set_focus(&focus.centers, focus.radius, focus.held());
        }
        if !wanted.is_empty() {
            dimension.request_chunks(&wanted);
        }
    }
}

#[derive(Default)]
struct Focus {
    centers: Vec<(i32, i32)>,
    counts: Vec<usize>,
    radius: i32,
}

impl Focus {
    fn add(&mut self, area: ChunkArea) {
        let center = area.center();
        let count = area.chunk_count();
        self.radius = self.radius.max(area.radius());
        match self.centers.iter().position(|&known| known == (center.x, center.y)) {
            Some(index) => self.counts[index] = self.counts[index].max(count),
            None => {
                self.centers.push((center.x, center.y));
                self.counts.push(count);
            }
        }
    }

    fn held(&self) -> usize {
        self.counts.iter().sum()
    }
}

pub fn kept_areas(members: Option<&ChunkLoaders>, loaders: &Query<(&ChunkLoader, Has<Ticking>)>) -> Vec<ChunkArea> {
    members
        .map_or(&[][..], ChunkLoaders::entities)
        .iter()
        .filter_map(|member| loaders.get(*member).ok())
        .map(|(loader, ticks)| loader.kept_area(ticks))
        .collect()
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunksLoaded;

pub fn mark_loaded_loaders(
    dimensions: Query<(&Dimension, &BlockEntityIndex, &ChunkLoaders)>,
    loaders: Query<(&ChunkLoader, Has<Ticking>, Has<ChunksLoaded>)>,
    actors: Option<Res<ActorLoadQueue>>,
    mut commands: Commands,
) {
    for (dimension, index, members) in &dimensions {
        let id = dimension.id();
        let spawned = |chunk: IVec2| index.has_spawned(dimension, (chunk.x, chunk.y)) && actors.as_ref().is_none_or(|actors| !actors.is_pending(id, chunk.x, chunk.y));
        for &member in members.entities() {
            let Ok((loader, ticks, marked)) = loaders.get(member) else { continue };
            let loaded = loader.loaded_area(ticks).chunks().all(spawned);
            if loaded && !marked {
                commands.entity(member).insert(ChunksLoaded);
            } else if !loaded && marked {
                commands.entity(member).remove::<ChunksLoaded>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_area_holds_every_chunk_within_its_radius() {
        let area = ChunkArea::around(IVec2::new(3, -2), 1);
        let chunks: Vec<IVec2> = area.chunks().collect();
        assert_eq!(chunks.len(), 9);
        assert!(area.contains(IVec2::new(4, -1)));
        assert!(!area.contains(IVec2::new(5, -2)));
        assert_eq!(area.center(), IVec2::new(3, -2));
        assert_eq!(ChunkArea::around(IVec2::ZERO, 0).chunks().collect::<Vec<_>>(), vec![IVec2::ZERO]);
    }

    #[test]
    fn a_circle_drops_the_corners_of_its_bounds() {
        let area = ChunkArea::circle(IVec2::ZERO, 2);
        assert_eq!(area.bounds(), IRect::new(-2, -2, 2, 2));
        assert!(area.contains(IVec2::new(2, 0)));
        assert!(!area.contains(IVec2::new(2, 2)));
        assert_eq!(area.chunks().count(), 13);
    }

    #[test]
    fn a_diamond_ticks_the_bds_offsets_around_its_centre() {
        for radius in 1..=8 {
            let area = ChunkArea::diamond(IVec2::new(5, -3), radius);
            let mut chunks: Vec<(i32, i32)> = area.chunks().map(|chunk| (chunk.x - 5, chunk.y + 3)).collect();
            chunks.sort_unstable();
            let (center, mut offsets) = area.tick_region();
            assert_eq!(center, (5, -3));
            offsets.sort_unstable();
            assert_eq!(chunks, offsets);
            assert_eq!(area.chunk_count(), offsets.len());
        }
    }

    #[test]
    fn loaders_sharing_a_centre_focus_generation_once() {
        let mut focus = Focus::default();
        focus.add(ChunkArea::circle(IVec2::new(2, 2), 4));
        focus.add(ChunkArea::diamond(IVec2::new(2, 2), 2));
        focus.add(ChunkArea::around(IVec2::new(9, 9), 1));
        assert_eq!(focus.centers, vec![(2, 2), (9, 9)]);
        assert_eq!(focus.radius, 4);
        assert_eq!(focus.held(), ChunkArea::circle(IVec2::ZERO, 4).chunk_count() + 9);
    }

    #[test]
    fn growing_an_area_widens_both_shapes() {
        assert_eq!(ChunkArea::around(IVec2::ZERO, 1).grown(1), ChunkArea::around(IVec2::ZERO, 2));
        assert_eq!(ChunkArea::circle(IVec2::ONE, 3).grown(2), ChunkArea::circle(IVec2::ONE, 5));
    }

    #[test]
    fn areas_overlap_when_their_bounds_touch() {
        let area = ChunkArea::around(IVec2::ZERO, 1);
        assert!(area.overlaps(&ChunkArea::circle(IVec2::new(3, 0), 2)));
        assert!(area.overlaps(&ChunkArea::around(IVec2::new(1, 1), 0)));
        assert!(!area.overlaps(&ChunkArea::circle(IVec2::new(4, 0), 2)));
    }

    mod loading {
        use super::super::*;
        use crate::block_edit::BlockBreaking;
        use crate::entity::components::transform::Transform;
        use crate::level::dimension_type::DimensionType;
        use crate::level::{DefaultLevel, DimensionId, InLevel, Level, levels};
        use crate::player::chunk_view::ChunkView;
        use crate::world::chunks::{UNLOAD_INTERVAL_TICKS, unload_distant_chunks, update_chunk_order};
        use crate::worldgen::flat::{FlatGenerator, FlatLayer};
        use bevy_ecs::prelude::{ChildOf, IntoScheduleConfigs, Schedule, With, World};
        use glam::Vec3;
        use std::time::{Duration, Instant};

        fn world() -> (World, Entity, DimensionId) {
            bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
            let dimension = Dimension::new(
                DimensionType::Overworld,
                FlatGenerator {
                    layers: vec![FlatLayer { block_id: 1, height: 4 }],
                    biome: 1,
                    air_id: 0,
                    min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                    sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
                },
            );
            let id = dimension.id();
            let mut world = World::new();
            let level = world.spawn(Level::in_memory("loaders", 0)).id();
            world.insert_resource(DefaultLevel(level));
            world.init_resource::<bevy_ecs::message::Messages<crate::world::chunks::DimensionSwitched>>();
            world.init_resource::<bevy_ecs::message::Messages<crate::block_edit::BlockBreakAborted>>();
            world.init_resource::<bevy_ecs::message::Messages<crate::world::chunks::ViewChanged>>();
            world.insert_resource(crate::core::config::LevelConfig {
                tick_distance: 1,
                ..crate::core::config::LevelConfig::default()
            });
            let entity = world.spawn((dimension, InLevel(level))).id();
            (world, entity, id)
        }

        fn loaded(world: &World, id: DimensionId, chunk: IVec2) -> bool {
            levels::dimension(world, id).is_some_and(|dimension| is_loaded(dimension, chunk))
        }

        fn run_until(world: &mut World, schedule: &mut Schedule, id: DimensionId, done: impl Fn(&World) -> bool) {
            let start = Instant::now();
            while !done(world) {
                schedule.run(world);
                levels::dimension_mut(world, id).unwrap().tick();
                assert!(start.elapsed() < Duration::from_secs(30), "the chunks never loaded");
                std::thread::yield_now();
            }
        }

        fn streaming() -> Schedule {
            let mut schedule = Schedule::default();
            schedule.add_systems((update_chunk_order, request_loader_chunks).chain());
            schedule
        }

        fn unload_pass(world: &mut World) {
            let system = world.register_system(unload_distant_chunks);
            for _ in 0..UNLOAD_INTERVAL_TICKS {
                world.run_system(system).unwrap();
            }
        }

        #[test]
        fn a_loader_loads_its_area_and_holds_it_until_it_is_despawned() {
            let (mut world, dimension, id) = world();
            let area = ChunkArea::around(IVec2::new(20, 0), 1);
            let loader = world.spawn((ChunkLoader(area), LoaderOf(dimension))).id();
            let mut schedule = streaming();
            run_until(&mut world, &mut schedule, id, |world| area.chunks().all(|chunk| loaded(world, id, chunk)));

            unload_pass(&mut world);
            assert!(area.chunks().all(|chunk| loaded(&world, id, chunk)));

            world.despawn(loader);
            unload_pass(&mut world);
            assert!(area.chunks().all(|chunk| !loaded(&world, id, chunk)));
        }

        #[test]
        fn a_loader_is_marked_loaded_once_its_area_is_in_and_unmarked_when_it_moves() {
            let (mut world, dimension, id) = world();
            world.insert_resource(crate::registry::block_registry::BlockRegistry::new());
            world.init_resource::<crate::level::block_entity::BlockEntityCodecs>();
            let area = ChunkArea::around(IVec2::new(-30, 4), 1);
            let loader = world.spawn((ChunkLoader(area), LoaderOf(dimension))).id();
            let mut schedule = Schedule::default();
            schedule.add_systems((request_loader_chunks, crate::level::block_entity::track_block_entity_chunks, mark_loaded_loaders).chain());
            schedule.run(&mut world);
            assert!(!world.entity(loader).contains::<ChunksLoaded>());

            run_until(&mut world, &mut schedule, id, |world| world.entity(loader).contains::<ChunksLoaded>());
            assert!(area.chunks().all(|chunk| loaded(&world, id, chunk)));

            world.entity_mut(loader).insert(ChunkLoader(ChunkArea::around(IVec2::new(-60, 4), 0)));
            schedule.run(&mut world);
            assert!(!world.entity(loader).contains::<ChunksLoaded>());
        }

        #[test]
        fn despawning_the_dimension_takes_its_loaders_with_it() {
            let (mut world, dimension, _) = world();
            let loader = world.spawn((ChunkLoader(ChunkArea::around(IVec2::ZERO, 0)), LoaderOf(dimension))).id();
            world.despawn(dimension);
            assert!(world.get_entity(loader).is_err());
        }

        fn player(world: &mut World, id: DimensionId) -> Entity {
            world
                .spawn((
                    Transform::at(Vec3::new(8.0, 64.0, 8.0)),
                    ChunkView {
                        dimension: id,
                        radius: 1,
                        ..ChunkView::default()
                    },
                    BlockBreaking::default(),
                    id,
                ))
                .id()
        }

        fn view_loader(world: &mut World, player: Entity, ticks: bool) -> Option<ChunkArea> {
            world
                .query_filtered::<(&ChunkLoader, &ChildOf, Has<Ticking>), With<crate::player::chunk_view::ViewLoader>>()
                .iter(world)
                .find(|(_, parent, ticking)| parent.parent() == player && *ticking == ticks)
                .map(|(loader, ..)| loader.0)
        }

        #[test]
        fn a_player_view_loads_the_chunks_around_them_and_lets_them_go_when_they_leave() {
            let (mut world, _, id) = world();
            let player = player(&mut world, id);
            let mut schedule = streaming();
            let around = ChunkArea::circle(IVec2::ZERO, 2);
            run_until(&mut world, &mut schedule, id, |world| around.chunks().all(|chunk| loaded(world, id, chunk)));
            assert_eq!(view_loader(&mut world, player, false), Some(around));
            assert_eq!(view_loader(&mut world, player, true), Some(ChunkArea::diamond(IVec2::ZERO, 1)));

            world.get_mut::<Transform>(player).unwrap().position.x = 16_000.0;
            schedule.run(&mut world);
            assert_eq!(view_loader(&mut world, player, false), Some(ChunkArea::circle(IVec2::new(1000, 0), 2)));
            assert_eq!(view_loader(&mut world, player, true), Some(ChunkArea::diamond(IVec2::new(1000, 0), 1)));
            unload_pass(&mut world);
            assert!(around.chunks().all(|chunk| !loaded(&world, id, chunk)));

            world.despawn(player);
            assert_eq!(world.query::<&ChunkLoader>().iter(&world).count(), 0);
        }

        #[test]
        fn changing_the_dimension_aborts_the_break_that_was_running() {
            let (mut world, _, id) = world();
            let player = player(&mut world, id);
            let position = glam::IVec3::new(8, 63, 8);
            world.get_mut::<BlockBreaking>(player).unwrap().current = Some(crate::block_edit::BlockBreakHandler::new(position, 1, crate::block::BlockId(1), 0.1));
            world.entity_mut(player).insert(DimensionId(id.0 + 1));
            streaming().run(&mut world);
            let mut aborted = world.resource_mut::<bevy_ecs::message::Messages<crate::block_edit::BlockBreakAborted>>();
            let aborted: Vec<_> = aborted.drain().map(|aborted| (aborted.entity, aborted.dimension, aborted.position, aborted.sequence)).collect();
            assert_eq!(aborted, [(player, id, position, None)]);
        }

        #[test]
        fn a_player_moving_away_does_not_cancel_a_chunk_another_loader_still_wants() {
            let (mut world, dimension, id) = world();
            let wanted = IVec2::new(0, 0);
            world.spawn((ChunkLoader(ChunkArea::around(wanted, 0)), LoaderOf(dimension)));
            let player = player(&mut world, id);
            let mut schedule = streaming();
            schedule.run(&mut world);
            schedule.run(&mut world);
            world.get_mut::<Transform>(player).unwrap().position.x = 16_000.0;
            run_until(&mut world, &mut schedule, id, |world| loaded(world, id, wanted));
        }
    }
}
