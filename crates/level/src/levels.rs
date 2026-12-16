use crate::generator::dimension::Dimension;
use crate::level::Level;
use crate::light::Light;
use crate::storage::LevelStorage;
use crate::world_state::WorldState;
use crate::{BlockUpdated, DimensionId};
use bevy_ecs::prelude::{Component, Entity, MessageWriter, Query, Res, Resource, World};
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::Mut;
use chorus_block::BlockId;
use chorus_core::math::BlockPos;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultLevel(pub Entity);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = LevelDimensions)]
pub struct InLevel(pub Entity);

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = InLevel, linked_spawn)]
pub struct LevelDimensions(Vec<Entity>);

impl LevelDimensions {
    pub fn entities(&self) -> &[Entity] {
        &self.0
    }
}

#[derive(Resource, Debug, Default)]
pub struct DimensionIndex(HashMap<DimensionId, Entity>);

impl DimensionIndex {
    pub fn get(&self, id: DimensionId) -> Option<Entity> {
        self.0.get(&id).copied()
    }

    pub(crate) fn insert(&mut self, id: DimensionId, entity: Entity) -> Option<Entity> {
        self.0.insert(id, entity).filter(|replaced| *replaced != entity)
    }

    pub(crate) fn remove(&mut self, id: DimensionId, entity: Entity) {
        if self.0.get(&id) == Some(&entity) {
            self.0.remove(&id);
        }
    }
}

pub trait DimensionAccess {
    fn dimension(&self, id: DimensionId) -> Option<&Dimension>;

    fn has_dimension(&self, id: DimensionId) -> bool {
        self.dimension(id).is_some()
    }

    fn get_block(&self, dim: DimensionId, pos: BlockPos, layer: usize) -> Option<BlockId> {
        self.dimension(dim)?.get_block(pos, layer)
    }

    fn get_block_entity(&self, dim: DimensionId, pos: BlockPos) -> Option<&nbtx::Value> {
        self.dimension(dim)?.get_block_entity(pos)
    }

    fn light(&self, dim: DimensionId, pos: BlockPos) -> Option<Light> {
        self.dimension(dim)?.light(pos.into())
    }

    fn resolve_block_tag(&self, dim: DimensionId, tag: &nbtx::Compound) -> Option<i32> {
        self.dimension(dim)?.resolve_block_tag(tag)
    }

    fn network_id(&self, dim: DimensionId) -> Option<i32> {
        self.dimension(dim).map(Dimension::network_id)
    }

    fn network_ids(&self, dim: DimensionId) -> Option<&[i32]> {
        self.dimension(dim).map(Dimension::network_ids)
    }
}

pub trait DimensionAccessMut: DimensionAccess {
    fn dimension_mut(&mut self, id: DimensionId) -> Option<&mut Dimension>;

    fn set_block_entity(&mut self, dim: DimensionId, pos: BlockPos, data: nbtx::Value) -> bool {
        self.dimension_mut(dim).is_some_and(|dimension| dimension.set_block_entity(pos, data))
    }

    fn remove_block_entity(&mut self, dim: DimensionId, pos: BlockPos) -> bool {
        self.dimension_mut(dim).is_some_and(|dimension| dimension.remove_block_entity(pos))
    }

    fn set_block(&mut self, dim: DimensionId, pos: BlockPos, layer: usize, block: BlockId, writer: &mut MessageWriter<BlockUpdated>) -> bool {
        let changed = self.dimension_mut(dim).is_some_and(|dimension| dimension.set_block(pos, layer, block));
        if changed {
            writer.write(BlockUpdated { dimension: dim, pos, layer, block });
        }
        changed
    }

    fn set_block_keeping_entity(&mut self, dim: DimensionId, pos: BlockPos, layer: usize, block: BlockId, writer: &mut MessageWriter<BlockUpdated>) -> bool {
        let entity = self.get_block_entity(dim, pos).cloned();
        let changed = self.set_block(dim, pos, layer, block, writer);
        if changed && let Some(entity) = entity {
            self.set_block_entity(dim, pos, entity);
        }
        changed
    }
}

impl DimensionAccess for Dimension {
    fn dimension(&self, id: DimensionId) -> Option<&Dimension> {
        (self.id() == id).then_some(self)
    }
}

impl DimensionAccessMut for Dimension {
    fn dimension_mut(&mut self, id: DimensionId) -> Option<&mut Dimension> {
        (self.id() == id).then_some(self)
    }
}

#[derive(SystemParam)]
pub struct Dimensions<'w, 's> {
    index: Res<'w, DimensionIndex>,
    query: Query<'w, 's, &'static Dimension>,
}

impl Dimensions<'_, '_> {
    pub fn entity(&self, id: DimensionId) -> Option<Entity> {
        self.index.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Dimension> {
        self.query.iter()
    }
}

impl DimensionAccess for Dimensions<'_, '_> {
    fn dimension(&self, id: DimensionId) -> Option<&Dimension> {
        self.query.get(self.index.get(id)?).ok()
    }
}

#[derive(SystemParam)]
pub struct DimensionsMut<'w, 's> {
    index: Res<'w, DimensionIndex>,
    query: Query<'w, 's, &'static mut Dimension>,
}

impl DimensionsMut<'_, '_> {
    pub fn entity(&self, id: DimensionId) -> Option<Entity> {
        self.index.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Dimension> {
        self.query.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Dimension> {
        self.query.iter_mut().map(|dimension| dimension.into_inner())
    }
}

impl DimensionAccess for DimensionsMut<'_, '_> {
    fn dimension(&self, id: DimensionId) -> Option<&Dimension> {
        self.query.get(self.index.get(id)?).ok()
    }
}

impl DimensionAccessMut for DimensionsMut<'_, '_> {
    fn dimension_mut(&mut self, id: DimensionId) -> Option<&mut Dimension> {
        self.query.get_mut(self.index.get(id)?).ok().map(|dimension| dimension.into_inner())
    }
}

#[derive(SystemParam)]
pub struct Levels<'w, 's> {
    default: Res<'w, DefaultLevel>,
    query: Query<'w, 's, &'static Level>,
}

impl Levels<'_, '_> {
    pub fn default_entity(&self) -> Entity {
        self.default.0
    }

    pub fn default(&self) -> &Level {
        self.query.get(self.default.0).expect("the default level exists")
    }

    pub fn get(&self, entity: Entity) -> Option<&Level> {
        self.query.get(entity).ok()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Level> {
        self.query.iter()
    }
}

#[derive(SystemParam)]
pub struct LevelsMut<'w, 's> {
    default: Res<'w, DefaultLevel>,
    query: Query<'w, 's, &'static mut Level>,
}

impl LevelsMut<'_, '_> {
    pub fn default_entity(&self) -> Entity {
        self.default.0
    }

    pub fn default(&self) -> &Level {
        self.query.get(self.default.0).expect("the default level exists")
    }

    pub fn default_mut(&mut self) -> &mut Level {
        self.query.get_mut(self.default.0).expect("the default level exists").into_inner()
    }

    pub fn get(&self, entity: Entity) -> Option<&Level> {
        self.query.get(entity).ok()
    }

    pub fn get_mut(&mut self, entity: Entity) -> Option<&mut Level> {
        self.query.get_mut(entity).ok().map(|level| level.into_inner())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Level> {
        self.query.iter()
    }
}

#[derive(SystemParam)]
pub struct LevelOf<'w, 's> {
    index: Res<'w, DimensionIndex>,
    in_level: Query<'w, 's, &'static InLevel>,
}

impl LevelOf<'_, '_> {
    pub fn get(&self, dim: DimensionId) -> Option<Entity> {
        Some(self.in_level.get(self.index.get(dim)?).ok()?.0)
    }
}

#[derive(SystemParam)]
pub struct LevelStates<'w, 's> {
    default: Res<'w, DefaultLevel>,
    level_of: LevelOf<'w, 's>,
    states: Query<'w, 's, &'static WorldState>,
}

impl LevelStates<'_, '_> {
    pub fn level_of(&self, dim: DimensionId) -> Option<Entity> {
        self.level_of.get(dim)
    }

    pub fn state(&self, dim: DimensionId) -> Option<&WorldState> {
        self.states.get(self.level_of.get(dim)?).ok()
    }

    pub fn default(&self) -> &WorldState {
        self.states.get(self.default.0).expect("the default level exists")
    }

    pub fn state_or_default(&self, dim: DimensionId) -> &WorldState {
        self.state(dim).unwrap_or_else(|| self.default())
    }

    pub fn of_level(&self, level: Entity) -> Option<&WorldState> {
        self.states.get(level).ok()
    }
}

#[derive(SystemParam)]
pub struct LevelStatesMut<'w, 's> {
    default: Res<'w, DefaultLevel>,
    level_of: LevelOf<'w, 's>,
    states: Query<'w, 's, &'static mut WorldState>,
}

impl LevelStatesMut<'_, '_> {
    pub fn level_of(&self, dim: DimensionId) -> Option<Entity> {
        self.level_of.get(dim)
    }

    pub fn state(&self, dim: DimensionId) -> Option<&WorldState> {
        self.states.get(self.level_of.get(dim)?).ok()
    }

    pub fn state_mut(&mut self, dim: DimensionId) -> Option<&mut WorldState> {
        let level = self.level_of.get(dim)?;
        self.states.get_mut(level).ok().map(|state| state.into_inner())
    }

    pub fn default(&self) -> &WorldState {
        self.states.get(self.default.0).expect("the default level exists")
    }

    pub fn state_or_default(&self, dim: DimensionId) -> &WorldState {
        self.state(dim).unwrap_or_else(|| self.default())
    }

    pub fn default_mut(&mut self) -> &mut WorldState {
        self.states.get_mut(self.default.0).expect("the default level exists").into_inner()
    }

    pub fn of_level(&self, level: Entity) -> Option<&WorldState> {
        self.states.get(level).ok()
    }

    pub fn of_level_mut(&mut self, level: Entity) -> Option<&mut WorldState> {
        self.states.get_mut(level).ok().map(|state| state.into_inner())
    }
}

pub fn level_of(world: &World, dim: DimensionId) -> Option<Entity> {
    let entity = world.get_resource::<DimensionIndex>()?.get(dim)?;
    Some(world.get::<InLevel>(entity)?.0)
}

pub fn state(world: &World, dim: DimensionId) -> Option<&WorldState> {
    world.get::<WorldState>(level_of(world, dim)?)
}

pub fn state_mut(world: &mut World, dim: DimensionId) -> Option<Mut<'_, WorldState>> {
    let level = level_of(world, dim)?;
    world.get_mut::<WorldState>(level)
}

pub fn default_state(world: &World) -> &WorldState {
    world.get::<WorldState>(world.resource::<DefaultLevel>().0).expect("the default level exists")
}

pub fn default_state_mut(world: &mut World) -> Mut<'_, WorldState> {
    let entity = world.resource::<DefaultLevel>().0;
    world.get_mut::<WorldState>(entity).expect("the default level exists")
}

pub fn default_level(world: &World) -> &Level {
    world.get::<Level>(world.resource::<DefaultLevel>().0).expect("the default level exists")
}

pub fn default_level_mut(world: &mut World) -> Mut<'_, Level> {
    let entity = world.resource::<DefaultLevel>().0;
    world.get_mut::<Level>(entity).expect("the default level exists")
}

pub fn dimension(world: &World, id: DimensionId) -> Option<&Dimension> {
    world.get::<Dimension>(world.get_resource::<DimensionIndex>()?.get(id)?)
}

pub fn dimension_mut(world: &mut World, id: DimensionId) -> Option<Mut<'_, Dimension>> {
    let entity = world.get_resource::<DimensionIndex>()?.get(id)?;
    world.get_mut::<Dimension>(entity)
}

pub fn dimensions(world: &World) -> Vec<&Dimension> {
    world.try_query::<&Dimension>().map(|mut query| query.iter(world).collect()).unwrap_or_default()
}

pub fn save_levels(world: &mut World) -> usize {
    let saved = world.query::<&mut Dimension>().iter_mut(world).map(|mut dimension| dimension.save()).sum();
    for (level, state) in world.query::<(&Level, &WorldState)>().iter(world) {
        level.save_level_data(state);
    }
    saved
}

pub fn save_levels_blocking(world: &mut World) -> usize {
    let saved = save_levels(world);
    for level in world.query::<&Level>().iter(world) {
        level.flush_blocking();
    }
    saved
}

pub fn unsaved_chunks(world: &mut World) -> usize {
    world.query::<&Dimension>().iter(world).map(Dimension::unsaved_count).sum()
}

pub fn level_storages(world: &mut World) -> Vec<Arc<LevelStorage>> {
    world.query::<&Level>().iter(world).filter_map(Level::storage).cloned().collect()
}

#[derive(Resource, Debug, Default)]
pub struct OpenStorages(HashMap<PathBuf, Weak<LevelStorage>>);

impl OpenStorages {
    pub fn get(&mut self, path: &Path) -> Option<Arc<LevelStorage>> {
        self.0.retain(|_, storage| storage.strong_count() > 0);
        self.0.get(path)?.upgrade()
    }

    pub fn insert(&mut self, storage: &Arc<LevelStorage>) {
        self.0.insert(storage.path().to_path_buf(), Arc::downgrade(storage));
    }
}
