use super::codec::{BlockEntityCodecs, Insert, Stored};
use super::component::{BlockEntities, BlockEntity, BlockEntityIndex, BlockEntityOf, ClientNbt, Destroyed, KeptNbt, Pending, Unsaved};
use crate::chunk::Chunk;
use crate::generator::dimension::{ChunkEvent, Dimension};
use crate::tick::ChunkPos;
use bevy_ecs::prelude::{Entity, Mut, SystemSet, With, World};
use bevy_ecs::world::DeferredWorld;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use tracing::warn;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockEntitySystems {
    Reconcile,
    Track,
    Refresh,
}

pub type StoredBlockEntities = FxHashMap<ChunkPos, Vec<crate::chunk::BlockEntity>>;

const BASE_KEYS: [&str; 4] = ["id", "x", "y", "z"];
const MOVABLE: &str = "isMovable";
const ITEMS: &str = "Items";

fn dimensions(world: &mut World) -> Vec<Entity> {
    let mut found: Vec<(crate::DimensionId, Entity)> = world.query::<(Entity, &Dimension)>().iter(world).map(|(entity, dimension)| (dimension.id(), entity)).collect();
    found.sort();
    found.into_iter().map(|(_, entity)| entity).collect()
}

fn with_codecs<T>(world: &mut World, run: impl FnOnce(&mut World, &mut BlockEntityCodecs) -> T) -> Option<T> {
    if !world.contains_resource::<BlockEntityCodecs>() || !world.contains_resource::<BlockRegistry>() {
        return None;
    }
    Some(world.resource_scope(|world, mut codecs: Mut<BlockEntityCodecs>| {
        let registry = world.resource_ref::<BlockRegistry>();
        codecs.refresh(&registry);
        run(world, &mut codecs)
    }))
}

fn int_of(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

fn id_of(tag: &nbtx::Compound) -> Option<&[u8]> {
    match tag.get("id".as_bytes()) {
        Some(nbtx::Value::String(value)) => Some(value.as_slice()),
        _ => None,
    }
}

fn block_entity_id(registry: &BlockRegistry, block: i32) -> Option<&str> {
    registry.component::<BlockEntityComponent>(BlockId(block)).map(|component| component.id.as_ref())
}

struct Found {
    pos: IVec3,
    block: i32,
    nbt: Option<usize>,
}

fn found_in(chunk: &Chunk, registry: &BlockRegistry, codecs: &BlockEntityCodecs) -> (Vec<Found>, Vec<usize>) {
    let mut found = Vec::new();
    let mut taken = Vec::new();
    let mut seen = FxHashSet::default();
    for (index, entity) in chunk.block_entities().iter().enumerate() {
        let Some(tag) = entity.data.as_compound() else { continue };
        let (Some(x), Some(y), Some(z)) = (int_of(tag, "x"), int_of(tag, "y"), int_of(tag, "z")) else {
            continue;
        };
        let Some(block) = chunk.get_block((x & 15) as u8, y, (z & 15) as u8, 0) else { continue };
        if !codecs.needs_entity(block) {
            continue;
        }
        taken.push(index);
        let matches = block_entity_id(registry, block).is_some_and(|id| id_of(tag) == Some(id.as_bytes()));
        let pos = IVec3::new(x, y, z);
        if matches && seen.insert(pos) {
            found.push(Found { pos, block, nbt: Some(index) });
        }
    }
    let mut values = Vec::new();
    for (offset, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
        let Some(layer) = sub_chunk.layers().first() else { continue };
        values.clear();
        layer.extend_values(&mut values);
        if !values.iter().any(|&block| codecs.needs_entity(block)) {
            continue;
        }
        let base_y = (i32::from(chunk.min_sub_chunk_y()) + offset as i32) * 16;
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..16u8 {
                    let block = sub_chunk.get(x, y, z, 0);
                    if !codecs.needs_entity(block) {
                        continue;
                    }
                    let pos = IVec3::new(chunk.x * 16 + i32::from(x), base_y + i32::from(y), chunk.z * 16 + i32::from(z));
                    if seen.insert(pos) {
                        found.push(Found { pos, block, nbt: None });
                    }
                }
            }
        }
    }
    (found, taken)
}

struct Spawn {
    pos: IVec3,
    kept: KeptNbt,
    inserts: Vec<Insert>,
}

fn prepare(world: &World, codecs: &mut BlockEntityCodecs, dimension: &Dimension, block: i32, pos: IVec3, nbt: Option<&nbtx::Compound>) -> Spawn {
    let registry = world.resource::<BlockRegistry>();
    let stored = Stored { pos, nbt, dimension };
    let mut inserts = Vec::new();
    let mut claimed: Vec<Box<[u8]>> = BASE_KEYS.iter().map(|key| Box::<[u8]>::from(key.as_bytes())).collect();
    let indices: Vec<usize> = codecs.codecs_of(block).to_vec();
    for index in indices {
        if let Some(loaded) = codecs.codecs[index].load(world, registry, BlockId(block), &stored) {
            if let Some(key) = loaded.keys.iter().find(|key| claimed.contains(key)) {
                warn!("two block entity codecs claim the key {} at {pos}", String::from_utf8_lossy(key));
            }
            inserts.push(loaded.insert);
            claimed.extend(loaded.keys);
        }
    }
    let mut tag = nbt.cloned().unwrap_or_default();
    claimed.retain(|key| tag.contains_key(&**key));
    for key in &claimed {
        if let Some(value) = tag.get_mut(&**key) {
            *value = nbtx::Value::Byte(0);
        }
    }
    Spawn {
        pos,
        kept: KeptNbt {
            tag,
            claimed: claimed.into_boxed_slice(),
        },
        inserts,
    }
}

fn spawn(world: &mut World, codecs: &mut BlockEntityCodecs, dimension: Entity, spawns: Vec<Spawn>) {
    let mut spawned = Vec::with_capacity(spawns.len());
    for Spawn { pos, kept, inserts } in spawns {
        let mut entity = world.spawn((BlockEntity { pos }, BlockEntityOf(dimension), kept));
        for insert in inserts {
            insert(&mut entity);
        }
        spawned.push(entity.id());
    }
    for entity in spawned {
        let client = client_bytes(world, codecs, entity);
        world.entity_mut(entity).insert(ClientNbt(client));
    }
}

fn spawn_chunk(world: &mut World, codecs: &mut BlockEntityCodecs, dimension: Entity, position: ChunkPos) {
    let Some(entry) = world.get::<Dimension>(dimension) else { return };
    let Some(chunk) = entry.get_chunk(position.0, position.1) else { return };
    let registry = world.resource::<BlockRegistry>();
    let (found, taken) = found_in(chunk, registry, codecs);
    let spawns: Vec<Spawn> = found
        .iter()
        .map(|found| {
            let nbt = found.nbt.and_then(|index| chunk.block_entities()[index].data.as_compound());
            prepare(world, codecs, entry, found.block, found.pos, nbt)
        })
        .collect();
    if let Some(mut entry) = world.get_mut::<Dimension>(dimension) {
        entry.take_block_entities(position, &taken);
    }
    spawn(world, codecs, dimension, spawns);
}

fn despawn_chunk(world: &mut World, dimension: Entity, position: ChunkPos) {
    let Some(index) = world.get::<BlockEntityIndex>(dimension) else { return };
    let entities: Vec<Entity> = index.in_chunk(position).map(|(_, entity)| entity).collect();
    for entity in entities {
        world.despawn(entity);
    }
}

fn track_dimension(world: &mut World, codecs: &mut BlockEntityCodecs, dimension: Entity) {
    let Some(mut entry) = world.get_mut::<Dimension>(dimension) else { return };
    entry.install_block_entity_blocks(codecs.blocks());
    let entry = world.get::<Dimension>(dimension).expect("the dimension exists");
    let cursor = world.get::<BlockEntityIndex>(dimension).and_then(|index| index.cursor);
    let end = entry.chunk_event_cursor();
    let events = match entry.chunk_events_since(cursor.unwrap_or(0)) {
        Some(events) => events.to_vec(),
        None => {
            let index = world.get::<BlockEntityIndex>(dimension).expect("dimensions have an index");
            let indexed: FxHashSet<ChunkPos> = index.chunks().collect();
            let loaded: FxHashSet<ChunkPos> = entry.loaded_chunks().map(|(position, _)| position).collect();
            let mut events: Vec<ChunkEvent> = indexed.difference(&loaded).map(|&(x, z)| ChunkEvent::Unloaded(x, z)).collect();
            events.extend(loaded.difference(&indexed).map(|&(x, z)| ChunkEvent::Loaded(x, z)));
            events
        }
    };
    if let Some(mut index) = world.get_mut::<BlockEntityIndex>(dimension) {
        index.cursor = Some(end);
    }
    let position_of = |event: &ChunkEvent| match *event {
        ChunkEvent::Loaded(x, z) | ChunkEvent::Unloaded(x, z) => (x, z),
    };
    let last: FxHashMap<ChunkPos, usize> = events.iter().enumerate().map(|(index, event)| (position_of(event), index)).collect();
    let events = events
        .into_iter()
        .enumerate()
        .filter(|(index, event)| last.get(&position_of(event)) == Some(index))
        .map(|(_, event)| event);
    for event in events {
        match event {
            ChunkEvent::Loaded(x, z) => {
                despawn_chunk(world, dimension, (x, z));
                spawn_chunk(world, codecs, dimension, (x, z));
            }
            ChunkEvent::Unloaded(x, z) => despawn_chunk(world, dimension, (x, z)),
        }
    }
}

pub fn track_block_entity_chunks(world: &mut World) {
    let dimensions = dimensions(world);
    with_codecs(world, |world, codecs| {
        for dimension in dimensions {
            track_dimension(world, codecs, dimension);
        }
    });
}

fn placed_nbt<'a>(dimension: &'a Dimension, pos: IVec3, id: &str) -> Option<(usize, &'a nbtx::Compound)> {
    let chunk = dimension.get_chunk(pos.x >> 4, pos.z >> 4)?;
    chunk.block_entities().iter().enumerate().find_map(|(index, entity)| {
        let tag = entity.data.as_compound()?;
        let at = (int_of(tag, "x")?, int_of(tag, "y")?, int_of(tag, "z")?);
        (at == (pos.x, pos.y, pos.z) && id_of(tag) == Some(id.as_bytes())).then_some((index, tag))
    })
}

fn reconcile_dimension(world: &mut World, codecs: &mut BlockEntityCodecs, dimension: Entity) {
    let Some(mut entry) = world.get_mut::<Dimension>(dimension) else { return };
    entry.install_block_entity_blocks(codecs.blocks());
    let swaps = entry.take_block_swaps();
    if swaps.is_empty() {
        return;
    }
    let mut first: FxHashMap<IVec3, i32> = FxHashMap::default();
    let mut order = Vec::new();
    for swap in swaps {
        if let std::collections::hash_map::Entry::Vacant(vacant) = first.entry(swap.pos) {
            vacant.insert(swap.old);
            order.push(swap.pos);
        }
    }
    let mut despawned = Vec::new();
    let mut spawns = Vec::new();
    let mut placed: FxHashMap<ChunkPos, Vec<usize>> = FxHashMap::default();
    {
        let entry = world.get::<Dimension>(dimension).expect("the dimension exists");
        let index = world.get::<BlockEntityIndex>(dimension).expect("dimensions have an index");
        let registry = world.resource::<BlockRegistry>();
        for pos in order {
            let old = first[&pos];
            let Some(new) = entry.get_block(pos.into(), 0).map(BlockId::raw) else { continue };
            let wanted = codecs.needs_entity(new).then(|| block_entity_id(registry, new)).flatten();
            let existing = index.get(pos);
            let kept = existing.is_some() && wanted.is_some() && block_entity_id(registry, old) == wanted;
            if kept {
                continue;
            }
            if let Some(existing) = existing {
                despawned.push(existing);
            }
            if let Some(id) = wanted {
                let stored = placed_nbt(entry, pos, id);
                spawns.push(prepare(world, codecs, entry, new, pos, stored.map(|(_, tag)| tag)));
                if let Some((index, _)) = stored {
                    placed.entry((pos.x >> 4, pos.z >> 4)).or_default().push(index);
                }
            }
        }
    }
    if let Some(mut entry) = world.get_mut::<Dimension>(dimension) {
        for (chunk, taken) in placed {
            entry.take_block_entities(chunk, &taken);
        }
    }
    for entity in despawned {
        if let Ok(mut entity) = world.get_entity_mut(entity) {
            entity.insert(Destroyed);
            entity.despawn();
        }
    }
    spawn(world, codecs, dimension, spawns);
}

pub fn reconcile_block_entities(world: &mut World) {
    let dimensions = dimensions(world);
    with_codecs(world, |world, codecs| {
        for dimension in dimensions {
            reconcile_dimension(world, codecs, dimension);
        }
    });
}

fn current_block(world: &World, entity: Entity) -> Option<BlockId> {
    let pos = world.get::<BlockEntity>(entity)?.pos;
    world.get::<Dimension>(world.get::<BlockEntityOf>(entity)?.0)?.get_block(pos.into(), 0)
}

fn assemble(world: &World, codecs: &mut BlockEntityCodecs, entity: Entity, block: BlockId, client: bool) -> Option<nbtx::Compound> {
    let pos = world.get::<BlockEntity>(entity)?.pos;
    let base = world.resource::<BlockRegistry>().component::<BlockEntityComponent>(block)?;
    let kept = world.get::<KeptNbt>(entity);
    let mut written = base.base_tag(pos.x, pos.y, pos.z);
    let movable = written.shift_remove(MOVABLE.as_bytes());
    for index in 0..codecs.codecs.len() {
        if !client || codecs.is_synced(index) {
            codecs.codecs[index].save(world, entity, &mut written);
        }
    }
    let mut out = kept.map(|kept| kept.tag.clone()).unwrap_or_default();
    if let Some(kept) = kept {
        for key in kept.claimed.iter().filter(|key| !written.contains_key(&***key)) {
            out.shift_remove(&**key);
        }
    }
    if !out.contains_key(MOVABLE.as_bytes())
        && let Some(movable) = movable
    {
        written.insert(MOVABLE.into(), movable);
    }
    for (key, value) in written {
        out.insert(key, value);
    }
    if client {
        out.shift_remove(ITEMS.as_bytes());
    }
    Some(out)
}

fn client_bytes(world: &World, codecs: &mut BlockEntityCodecs, entity: Entity) -> Vec<u8> {
    current_block(world, entity)
        .and_then(|block| assemble(world, codecs, entity, block, true))
        .map_or_else(Vec::new, |tag| nbtx::to_varint_bytes(&nbtx::Value::Compound(tag)).expect("block entity nbt serializes"))
}

pub fn stored_nbt(world: &mut World, entity: Entity) -> Option<nbtx::Compound> {
    let block = current_block(world, entity)?;
    stored_nbt_as(world, entity, block)
}

pub fn detach_block_entity(world: &mut World, entity: Entity) {
    if let Ok(mut detached) = world.get_entity_mut(entity) {
        detached.remove::<BlockEntity>();
    }
}

pub fn attach_block_entity(world: &mut World, entity: Entity, pos: IVec3) {
    let Some(dimension) = world.get::<BlockEntityOf>(entity).map(|of| of.0) else { return };
    let replaced = world.get::<BlockEntityIndex>(dimension).and_then(|index| index.get(pos)).filter(|&current| current != entity);
    if let Some(replaced) = replaced {
        world.despawn(replaced);
    }
    world.entity_mut(entity).insert((BlockEntity { pos }, Pending, Unsaved));
}

pub fn restore_block_entity(world: &mut World, entity: Entity, nbt: &nbtx::Compound) {
    let (Some(block), Some(pos), Some(dimension)) = (
        current_block(world, entity),
        world.get::<BlockEntity>(entity).map(|at| at.pos),
        world.get::<BlockEntityOf>(entity).map(|of| of.0),
    ) else {
        return;
    };
    with_codecs(world, |world, codecs| {
        let Some(owner) = world.get::<Dimension>(dimension) else { return };
        let Spawn { kept, inserts, .. } = prepare(world, codecs, owner, block.raw(), pos, Some(nbt));
        let mut target = world.entity_mut(entity);
        target.insert(kept);
        for insert in inserts {
            insert(&mut target);
        }
        let client = client_bytes(world, codecs, entity);
        world.entity_mut(entity).insert(ClientNbt(client));
    });
}

pub fn stored_nbt_as(world: &mut World, entity: Entity, block: BlockId) -> Option<nbtx::Compound> {
    with_codecs(world, |world, codecs| assemble(world, codecs, entity, block, false)).flatten()
}

fn stored_in(world: &World, codecs: &mut BlockEntityCodecs, dimension: Entity, wanted: impl Fn(ChunkPos) -> bool) -> StoredBlockEntities {
    let mut stored = StoredBlockEntities::default();
    let Some(index) = world.get::<BlockEntityIndex>(dimension) else { return stored };
    for chunk in index.chunks().filter(|&chunk| wanted(chunk)) {
        let entities: Vec<crate::chunk::BlockEntity> = index
            .in_chunk(chunk)
            .filter_map(|(pos, entity)| {
                Some(crate::chunk::BlockEntity {
                    y: pos.y,
                    data: nbtx::Value::Compound(assemble(world, codecs, entity, current_block(world, entity)?, false)?),
                })
            })
            .collect();
        stored.insert(chunk, entities);
    }
    stored
}

pub fn stored_block_entities(world: &mut World, dimension: Entity, wanted: impl Fn(ChunkPos) -> bool) -> StoredBlockEntities {
    with_codecs(world, |world, codecs| stored_in(world, codecs, dimension, wanted)).unwrap_or_default()
}

pub(crate) fn stored_on_despawn(world: &mut DeferredWorld, dimension: Entity) -> StoredBlockEntities {
    let Some(mut codecs) = world.get_resource_mut::<BlockEntityCodecs>().map(|mut codecs| std::mem::take(&mut *codecs)) else {
        return StoredBlockEntities::default();
    };
    let dirty: FxHashSet<ChunkPos> = world.get::<Dimension>(dimension).map(|dimension| dimension.dirty_chunks().collect()).unwrap_or_default();
    let stored = if world.contains_resource::<BlockRegistry>() {
        stored_in(world, &mut codecs, dimension, |chunk| dirty.contains(&chunk))
    } else {
        StoredBlockEntities::default()
    };
    if let Some(mut slot) = world.get_resource_mut::<BlockEntityCodecs>() {
        *slot = codecs;
    }
    stored
}

pub fn refresh_block_entities(world: &mut World) {
    let pending: Vec<Entity> = world.query_filtered::<Entity, With<Pending>>().iter(world).collect();
    let unsaved: Vec<Entity> = world.query_filtered::<Entity, With<Unsaved>>().iter(world).collect();
    for &entity in &unsaved {
        let Some((pos, dimension)) = world.get::<BlockEntity>(entity).zip(world.get::<BlockEntityOf>(entity)).map(|(at, of)| (at.pos, of.0)) else {
            continue;
        };
        if let Some(mut dimension) = world.get_mut::<Dimension>(dimension) {
            dimension.mark_chunk_dirty(crate::tick::chunk_of(pos));
        }
        world.entity_mut(entity).remove::<Unsaved>();
    }
    if pending.is_empty() {
        return;
    }
    with_codecs(world, |world, codecs| {
        for &entity in &pending {
            let client = client_bytes(world, codecs, entity);
            let mut entity = world.entity_mut(entity);
            entity.remove::<Pending>();
            if entity.get::<ClientNbt>().is_none_or(|current| current.0 != client) {
                entity.insert(ClientNbt(client));
            }
        }
    });
}

pub fn block_entities_of(world: &World, dimension: Entity) -> &[Entity] {
    world.get::<BlockEntities>(dimension).map_or(&[], BlockEntities::entities)
}
