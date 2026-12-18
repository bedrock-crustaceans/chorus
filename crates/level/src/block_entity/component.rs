use crate::generator::dimension::{ChunkEvent, Dimension};
use crate::tick::{ChunkPos, chunk_of};
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::{Component, Entity};
use bevy_ecs::world::DeferredWorld;
use glam::IVec3;
use rustc_hash::FxHashMap;
use tracing::warn;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, on_insert = index_block_entity, on_discard = unindex_block_entity)]
pub struct BlockEntity {
    pub pos: IVec3,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = BlockEntities)]
pub struct BlockEntityOf(pub Entity);

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = BlockEntityOf, linked_spawn)]
pub struct BlockEntities(Vec<Entity>);

impl BlockEntities {
    pub fn entities(&self) -> &[Entity] {
        &self.0
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct KeptNbt {
    pub(crate) tag: nbtx::Compound,
    pub(crate) claimed: Box<[Box<[u8]>]>,
}

impl KeptNbt {
    pub fn get(&self, key: &str) -> Option<&nbtx::Value> {
        if self.is_claimed(key.as_bytes()) {
            return None;
        }
        self.tag.get(key.as_bytes())
    }

    pub(crate) fn is_claimed(&self, key: &[u8]) -> bool {
        self.claimed.iter().any(|claimed| **claimed == *key)
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientNbt(pub(crate) Vec<u8>);

impl ClientNbt {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet", immutable)]
pub struct Idle;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet", immutable)]
pub struct Destroyed;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet", immutable)]
pub struct DropsWithheld;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet", immutable)]
pub(crate) struct Pending;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet", immutable)]
pub(crate) struct Unsaved;

#[derive(Component, Debug, Default)]
pub struct BlockEntityIndex {
    cells: FxHashMap<IVec3, Entity>,
    chunks: FxHashMap<ChunkPos, Vec<(IVec3, Entity)>>,
    pub(crate) cursor: Option<u64>,
}

fn order(pos: IVec3) -> (i32, i32, i32) {
    (pos.x, pos.y, pos.z)
}

impl BlockEntityIndex {
    pub fn get(&self, pos: IVec3) -> Option<Entity> {
        self.cells.get(&pos).copied()
    }

    pub fn in_chunk(&self, chunk: ChunkPos) -> impl Iterator<Item = (IVec3, Entity)> + '_ {
        self.chunks.get(&chunk).into_iter().flatten().copied()
    }

    pub fn chunks(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.chunks.keys().copied()
    }

    pub fn has_spawned(&self, dimension: &Dimension, chunk: ChunkPos) -> bool {
        dimension.get_chunk(chunk.0, chunk.1).is_some()
            && self
                .cursor
                .and_then(|cursor| dimension.chunk_events_since(cursor))
                .is_some_and(|events| !events.contains(&ChunkEvent::Loaded(chunk.0, chunk.1)))
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    fn insert(&mut self, pos: IVec3, entity: Entity) -> Option<Entity> {
        let replaced = self.cells.insert(pos, entity).filter(|replaced| *replaced != entity);
        let cells = self.chunks.entry(chunk_of(pos)).or_default();
        if let Some(replaced) = replaced {
            cells.retain(|(_, held)| *held != replaced);
        }
        if let Err(at) = cells.binary_search_by_key(&order(pos), |(held, _)| order(*held)) {
            cells.insert(at, (pos, entity));
        }
        replaced
    }

    fn remove(&mut self, pos: IVec3, entity: Entity) {
        if self.cells.get(&pos) != Some(&entity) {
            return;
        }
        self.cells.remove(&pos);
        let chunk = chunk_of(pos);
        if let Some(cells) = self.chunks.get_mut(&chunk) {
            cells.retain(|(_, held)| *held != entity);
            if cells.is_empty() {
                self.chunks.remove(&chunk);
            }
        }
    }
}

fn located(world: &DeferredWorld, entity: Entity) -> Option<(IVec3, Entity)> {
    Some((world.get::<BlockEntity>(entity)?.pos, world.get::<BlockEntityOf>(entity)?.0))
}

fn index_block_entity(mut world: DeferredWorld, context: HookContext) {
    let Some((pos, dimension)) = located(&world, context.entity) else { return };
    let Some(mut index) = world.get_mut::<BlockEntityIndex>(dimension) else { return };
    if let Some(replaced) = index.insert(pos, context.entity) {
        warn!("a second block entity was spawned at {pos}, replacing the one before it");
        world.commands().entity(replaced).despawn();
    }
}

fn unindex_block_entity(mut world: DeferredWorld, context: HookContext) {
    let Some((pos, dimension)) = located(&world, context.entity) else { return };
    if let Some(mut index) = world.get_mut::<BlockEntityIndex>(dimension) {
        index.remove(pos, context.entity);
    }
}
