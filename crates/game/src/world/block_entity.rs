use crate::actor::item::spawn_item;
use crate::actor::orb::spawn_orbs;
use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block_edit::BlockBroken;
use crate::inventory::Inventory;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::chunk::Chunk;
use crate::level::generator::dimension::ChunkEvent;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::level::{Dimension, DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::{BlockStage, Blocks};
use crate::server::ServerState;
use atomicow::CowArc;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, IntoScheduleConfigs, Res, ResMut, Resource, SystemSet};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const SCAN_INTERVAL_TICKS: u32 = 20;
const PERSIST_INTERVAL_TICKS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockEntityKey {
    pub dimension: DimensionId,
    pub position: IVec3,
}

impl BlockEntityKey {
    pub const fn new(dimension: DimensionId, position: IVec3) -> Self {
        Self { dimension, position }
    }

    pub fn order(self) -> (DimensionId, i32, i32, i32) {
        (self.dimension, self.position.x, self.position.y, self.position.z)
    }

    pub fn chunk(self) -> (DimensionId, i32, i32) {
        (self.dimension, self.position.x >> 4, self.position.z >> 4)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Always,
    WhileActive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockEntityChanges {
    pub items: bool,
    pub progress: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockEntitySound {
    pub name: &'static str,
    pub data: i32,
}

#[derive(Clone, Debug, Default)]
pub struct BlockEntityOutcome {
    pub dirty: bool,
    pub replace_block: Option<BlockId>,
    pub changed: BlockEntityChanges,
    pub sounds: Vec<BlockEntitySound>,
}

pub struct BlockEntityContext<'a> {
    pub blocks: &'a BlockRegistry,
    pub items: &'a ItemRegistry,
    pub recipes: &'a RecipeRegistry,
    pub level: &'a dyn DimensionAccess,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
}

pub trait BlockEntityBehavior: Send + Sync {
    fn activation(&self) -> Activation;

    fn create(&self, nbt: Option<&nbtx::Value>, ctx: &BlockEntityContext) -> Box<dyn BlockEntityState>;

    fn nbt_is_active(&self, _nbt: &nbtx::Value, _ctx: &BlockEntityContext) -> bool {
        false
    }
}

pub trait BlockEntityState: Any + Send + Sync {
    fn tick(&mut self, ctx: &BlockEntityContext) -> BlockEntityOutcome;

    fn is_active(&self) -> bool;

    fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value;

    fn drops(&self) -> Vec<ItemStack>;

    fn experience_on_take(&mut self, _recipes: &RecipeRegistry, _slot: usize, _taken: &ItemStack) -> i32 {
        0
    }

    fn experience_on_break(&mut self, _recipes: &RecipeRegistry) -> i32 {
        0
    }

    fn sync_from_nbt(&mut self, _nbt: &nbtx::Value) {}

    fn inventory(&self) -> Option<&Inventory> {
        None
    }

    fn inventory_mut(&mut self) -> Option<&mut Inventory> {
        None
    }

    fn as_any(&self) -> &dyn Any;

    fn as_any_mut(&mut self) -> &mut dyn Any;
}

#[derive(Resource, Default)]
pub struct BlockEntityBehaviors {
    by_id: HashMap<String, Arc<dyn BlockEntityBehavior>>,
}

impl BlockEntityBehaviors {
    pub fn register(&mut self, id: &str, behavior: Arc<dyn BlockEntityBehavior>) {
        self.by_id.insert(id.to_owned(), behavior);
    }

    pub fn get(&self, id: &str) -> Option<&Arc<dyn BlockEntityBehavior>> {
        self.by_id.get(id)
    }
}

#[derive(Clone, Copy)]
pub struct BlockEntityEnv<'a> {
    pub blocks: &'a BlockRegistry,
    pub items: &'a ItemRegistry,
    pub recipes: &'a RecipeRegistry,
    pub level: &'a dyn DimensionAccess,
    pub behaviors: &'a BlockEntityBehaviors,
}

impl<'a> BlockEntityEnv<'a> {
    fn create_entry(&self, key: BlockEntityKey, block_id: BlockId, nbt: Option<&nbtx::Value>) -> Option<ActiveEntry> {
        let id = self.blocks.component::<BlockEntityComponent>(block_id)?.id.clone();
        let behavior = self.behaviors.get(&id)?;
        let ctx = context(self.blocks, self.items, self.recipes, self.level, key, block_id);
        Some(ActiveEntry {
            id,
            state: behavior.create(nbt, &ctx),
        })
    }

    fn wanted_in_chunk(&self, dimension: DimensionId, chunk: &'a Chunk) -> impl Iterator<Item = BlockEntityKey> + 'a {
        let env = *self;
        chunk.block_entities().iter().filter_map(move |entity| {
            let nbtx::Value::Compound(tag) = &entity.data else { return None };
            let key = BlockEntityKey::new(dimension, IVec3::new(int_of(tag, "x")?, int_of(tag, "y")?, int_of(tag, "z")?));
            let block = env.level.get_block(dimension, key.position.into(), 0)?;
            let behavior = env.behaviors.get(&env.blocks.component::<BlockEntityComponent>(block)?.id)?;
            let wanted = match behavior.activation() {
                Activation::Always => true,
                Activation::WhileActive => behavior.nbt_is_active(&entity.data, &context(env.blocks, env.items, env.recipes, env.level, key, block)),
            };
            wanted.then_some(key)
        })
    }
}

fn context<'a>(blocks: &'a BlockRegistry, items: &'a ItemRegistry, recipes: &'a RecipeRegistry, level: &'a dyn DimensionAccess, key: BlockEntityKey, block_id: BlockId) -> BlockEntityContext<'a> {
    BlockEntityContext {
        blocks,
        items,
        recipes,
        level,
        dimension: key.dimension,
        position: key.position,
        block_id,
    }
}

fn int_of(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

struct ActiveEntry {
    id: CowArc<'static, str>,
    state: Box<dyn BlockEntityState>,
}

#[derive(Resource, Default)]
pub struct ActiveBlockEntities {
    entries: HashMap<BlockEntityKey, ActiveEntry>,
    edited: Vec<(BlockEntityKey, Entity)>,
    pins: HashSet<BlockEntityKey>,
    cursors: HashMap<DimensionId, u64>,
    ticks: u32,
}

impl ActiveBlockEntities {
    pub fn activate(&mut self, env: BlockEntityEnv, key: BlockEntityKey) -> bool {
        if self.entries.contains_key(&key) {
            return true;
        }
        let Some(block_id) = env.level.get_block(key.dimension, key.position.into(), 0) else {
            return false;
        };
        let nbt = env.level.get_block_entity(key.dimension, key.position.into());
        let Some(entry) = env.create_entry(key, block_id, nbt) else {
            return false;
        };
        self.entries.insert(key, entry);
        true
    }

    pub fn state<T: BlockEntityState>(&self, key: &BlockEntityKey) -> Option<&T> {
        self.entries.get(key)?.state.as_any().downcast_ref()
    }

    pub fn state_mut<T: BlockEntityState>(&mut self, key: &BlockEntityKey) -> Option<&mut T> {
        self.entries.get_mut(key)?.state.as_any_mut().downcast_mut()
    }

    pub fn state_of(&self, key: &BlockEntityKey) -> Option<&dyn BlockEntityState> {
        self.entries.get(key).map(|entry| &*entry.state)
    }

    pub fn state_of_mut(&mut self, key: &BlockEntityKey) -> Option<&mut dyn BlockEntityState> {
        self.entries.get_mut(key).map(|entry| &mut *entry.state)
    }

    pub fn inventory(&self, key: &BlockEntityKey) -> Option<&Inventory> {
        self.entries.get(key)?.state.inventory()
    }

    pub fn inventory_mut(&mut self, key: &BlockEntityKey) -> Option<&mut Inventory> {
        self.entries.get_mut(key)?.state.inventory_mut()
    }

    pub fn take(&mut self, key: &BlockEntityKey) -> Option<Box<dyn BlockEntityState>> {
        self.entries.remove(key).map(|entry| entry.state)
    }

    pub fn take_as_nbt(&mut self, level: &dyn DimensionAccess, blocks: &BlockRegistry, items: &ItemRegistry, recipes: &RecipeRegistry, key: BlockEntityKey, block_id: BlockId) -> Option<nbtx::Value> {
        let entry = self.entries.remove(&key)?;
        self.edited.retain(|(edited, _)| *edited != key);
        Some(entry.state.to_nbt(&context(blocks, items, recipes, level, key, block_id)))
    }

    pub fn remove_dimension(&mut self, dimension: DimensionId) -> usize {
        let before = self.entries.len();
        self.entries.retain(|key, _| key.dimension != dimension);
        self.edited.retain(|(key, _)| key.dimension != dimension);
        self.pins.retain(|key| key.dimension != dimension);
        self.cursors.remove(&dimension);
        before - self.entries.len()
    }

    pub fn is_pinned(&self, key: &BlockEntityKey) -> bool {
        self.pins.contains(key)
    }

    pub fn contains(&self, key: &BlockEntityKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn mark_edited(&mut self, key: BlockEntityKey, by: Entity) {
        self.edited.push((key, by));
    }

    pub fn pin(&mut self, key: BlockEntityKey) {
        self.pins.insert(key);
    }

    pub fn replace_pins(&mut self, keys: impl IntoIterator<Item = BlockEntityKey>) {
        self.pins.clear();
        self.pins.extend(keys);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    pub fn editors_of(&self, key: &BlockEntityKey) -> Vec<Entity> {
        self.edited.iter().filter(|(edited, _)| edited == key).map(|(_, by)| *by).collect()
    }

    #[cfg(test)]
    pub fn forget_known_chunks(&mut self) {
        self.cursors.clear();
    }
}

#[derive(Message, Clone, Debug)]
pub struct BlockEntityUpdated {
    pub key: BlockEntityKey,
    pub changed: BlockEntityChanges,
    pub editors: Vec<Entity>,
    pub sounds: Vec<BlockEntitySound>,
}

pub fn group_by_key<K: std::hash::Hash + Eq, T>(entries: impl Iterator<Item = (K, T)>) -> HashMap<K, Vec<T>> {
    let mut grouped: HashMap<K, Vec<T>> = HashMap::new();
    for (key, value) in entries {
        grouped.entry(key).or_default().push(value);
    }
    grouped
}

pub fn track_chunks<'a>(store: &mut ActiveBlockEntities, env: BlockEntityEnv<'a>, dimensions: impl Iterator<Item = &'a Dimension>) {
    store.ticks = store.ticks.wrapping_add(1);
    let full_scan_due = store.ticks % SCAN_INTERVAL_TICKS == 1;

    let mut found: Vec<BlockEntityKey> = Vec::new();
    let mut unloaded: HashSet<(DimensionId, i32, i32)> = HashSet::new();
    for dimension in dimensions {
        let id = dimension.id();
        let known_cursor = store.cursors.get(&id).copied();
        match dimension.chunk_events_since(known_cursor.unwrap_or(0)) {
            Some(events) => {
                for event in events {
                    match *event {
                        ChunkEvent::Loaded(x, z) => {
                            if let Some(chunk) = dimension.get_chunk(x, z) {
                                found.extend(env.wanted_in_chunk(id, chunk));
                            }
                        }
                        ChunkEvent::Unloaded(x, z) => {
                            unloaded.insert((id, x, z));
                        }
                    }
                }
            }
            None if known_cursor.is_some() && !full_scan_due => continue,
            None => {
                for (_, chunk) in dimension.loaded_chunks() {
                    found.extend(env.wanted_in_chunk(id, chunk));
                }
            }
        }
        store.cursors.insert(id, dimension.chunk_event_cursor());
    }

    if !unloaded.is_empty() {
        store.entries.retain(|key, _| !unloaded.contains(&key.chunk()));
    }
    for key in found {
        store.activate(env, key);
    }
}

pub fn persist_leaving(store: &ActiveBlockEntities, dimension: &mut Dimension, blocks: &BlockRegistry, items: &ItemRegistry, recipes: &RecipeRegistry, leaving: impl Fn(i32, i32) -> bool) {
    let mut written = Vec::new();
    for (key, entry) in &store.entries {
        let (chunk_x, chunk_z) = (key.position.x >> 4, key.position.z >> 4);
        if key.dimension != dimension.id() || !leaving(chunk_x, chunk_z) {
            continue;
        }
        let block_id = dimension
            .get_block(key.position.into(), 0)
            .filter(|block| blocks.component::<BlockEntityComponent>(*block).is_some_and(|component| component.id == entry.id));
        if let Some(block_id) = block_id {
            written.push((*key, entry.state.to_nbt(&context(blocks, items, recipes, dimension, *key, block_id))));
        }
    }
    for (key, nbt) in written {
        dimension.set_block_entity(key.position.into(), nbt);
    }
}

pub fn tick_entries(
    store: &mut ActiveBlockEntities,
    level: &mut dyn DimensionAccessMut,
    blocks: &BlockRegistry,
    items: &ItemRegistry,
    recipes: &RecipeRegistry,
    apply_block: &mut dyn FnMut(&mut dyn DimensionAccessMut, BlockEntityKey, BlockId),
) -> Vec<BlockEntityUpdated> {
    let edits = std::mem::take(&mut store.edited);
    let persist_due = store.ticks.is_multiple_of(PERSIST_INTERVAL_TICKS);
    let editors_by_key = group_by_key(edits.into_iter());
    let mut keys: Vec<BlockEntityKey> = store.entries.keys().copied().collect();
    keys.sort_by_key(|key| key.order());

    let mut updates = Vec::new();
    for key in keys {
        let Some(stored_id) = store.entries.get(&key).map(|entry| entry.id.clone()) else { continue };
        let block_id = level
            .get_block(key.dimension, key.position.into(), 0)
            .filter(|block| blocks.component::<BlockEntityComponent>(*block).is_some_and(|component| component.id == stored_id));
        let Some(block_id) = block_id else {
            store.entries.remove(&key);
            continue;
        };
        let Some(entry) = store.entries.get_mut(&key) else { continue };

        let outcome = entry.state.tick(&context(blocks, items, recipes, level, key, block_id));
        let active = entry.state.is_active();
        let editors = editors_by_key.get(&key);
        let mut dirty = outcome.dirty || editors.is_some() || (active && persist_due);
        if let Some(replacement) = outcome.replace_block.filter(|replacement| *replacement != block_id) {
            apply_block(level, key, replacement);
            dirty = true;
        }

        let idle = !active && !store.pins.contains(&key);
        if dirty || idle {
            let nbt = entry.state.to_nbt(&context(blocks, items, recipes, level, key, block_id));
            level.set_block_entity(key.dimension, key.position.into(), nbt);
        }
        if outcome.changed.items || outcome.changed.progress || editors.is_some() || !outcome.sounds.is_empty() {
            updates.push(BlockEntityUpdated {
                key,
                changed: outcome.changed,
                editors: editors.cloned().unwrap_or_default(),
                sounds: outcome.sounds,
            });
        }
        if idle {
            store.entries.remove(&key);
        }
    }
    updates
}

#[derive(SystemParam)]
pub struct TrackBlockEntitiesParams<'w, 's> {
    level: Dimensions<'w, 's>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
    behaviors: Res<'w, BlockEntityBehaviors>,
    store: ResMut<'w, ActiveBlockEntities>,
}

pub fn track_loaded_block_entities(params: TrackBlockEntitiesParams) {
    let TrackBlockEntitiesParams {
        level,
        blocks,
        items,
        recipes,
        behaviors,
        mut store,
    } = params;
    track_chunks(
        &mut store,
        BlockEntityEnv {
            blocks: &blocks,
            items: &items,
            recipes: &recipes,
            level: &level,
            behaviors: &behaviors,
        },
        level.iter(),
    );
}

pub fn tick_block_entities(
    mut store: ResMut<ActiveBlockEntities>,
    mut level: DimensionsMut,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    mut block_writer: MessageWriter<BlockUpdated>,
    mut updates: MessageWriter<BlockEntityUpdated>,
    mut sounds: MessageWriter<LevelSoundRequest>,
) {
    let produced = tick_entries(&mut store, &mut level, &blocks, &items, &recipes, &mut |level, key, block| {
        level.set_block(key.dimension, key.position.into(), 0, block, &mut block_writer);
    });
    for update in produced {
        for sound in &update.sounds {
            sounds.write(LevelSoundRequest {
                dimension: update.key.dimension,
                name: sound.name.into(),
                position: update.key.position.as_vec3() + Vec3::splat(0.5),
                data: sound.data,
                source: None,
            });
        }
        updates.write(update);
    }
}

#[derive(SystemParam)]
pub struct DropBrokenBlockEntitiesParams<'w, 's> {
    reader: MessageReader<'w, 's, BlockBroken>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
    behaviors: Res<'w, BlockEntityBehaviors>,
    store: ResMut<'w, ActiveBlockEntities>,
    level: DimensionsMut<'w, 's>,
    server_state: ResMut<'w, ServerState>,
    commands: Commands<'w, 's>,
}

pub fn drop_broken_block_entities(params: DropBrokenBlockEntitiesParams) {
    let DropBrokenBlockEntitiesParams {
        mut reader,
        blocks,
        items,
        recipes,
        behaviors,
        mut store,
        mut level,
        mut server_state,
        mut commands,
    } = params;
    for message in reader.read() {
        let Some(id) = blocks.component::<BlockEntityComponent>(message.block_id).map(|component| component.id.clone()) else {
            continue;
        };
        if behaviors.get(&id).is_none() {
            continue;
        }
        let key = BlockEntityKey::new(message.dimension, message.position);

        let mut state = match store.entries.remove(&key) {
            Some(entry) => Some(entry.state),
            None => {
                let env = BlockEntityEnv {
                    blocks: &blocks,
                    items: &items,
                    recipes: &recipes,
                    level: &level,
                    behaviors: &behaviors,
                };
                let nbt = level.get_block_entity(key.dimension, key.position.into());
                env.create_entry(key, message.block_id, nbt).map(|entry| entry.state)
            }
        };
        store.edited.retain(|(edited, _)| *edited != key);
        level.remove_block_entity(key.dimension, key.position.into());

        let experience = state.as_mut().map_or(0, |state| state.experience_on_break(&recipes));
        for stack in state.iter().flat_map(|state| state.drops()) {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), key.position.as_vec3() + Vec3::splat(0.5), key.dimension);
        }
        spawn_orbs(&mut commands, &mut server_state, experience, key.position.as_vec3(), key.dimension);
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockEntitySystems;

pub struct BlockEntityPlugin;

impl Plugin for BlockEntityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveBlockEntities>()
            .init_resource::<BlockEntityBehaviors>()
            .add_message::<BlockEntityUpdated>()
            .configure_sets(Blocks, BlockEntitySystems.in_set(BlockStage::Entities))
            .add_systems(
                Blocks,
                (drop_broken_block_entities, track_loaded_block_entities, tick_block_entities).chain().in_set(BlockEntitySystems),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_edit::tests::flat_dimension;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;
    use std::sync::Mutex;

    const MARKER: &str = "Marker";

    struct Counting {
        activation: Activation,
        lifetime: u32,
        order: Arc<Mutex<Vec<IVec3>>>,
        replacement: Option<BlockId>,
    }

    struct CountingState {
        ticks: u32,
        lifetime: u32,
        order: Arc<Mutex<Vec<IVec3>>>,
        replacement: Option<BlockId>,
    }

    impl BlockEntityBehavior for Counting {
        fn activation(&self) -> Activation {
            self.activation
        }

        fn create(&self, nbt: Option<&nbtx::Value>, _ctx: &BlockEntityContext) -> Box<dyn BlockEntityState> {
            let ticks = match nbt {
                Some(nbtx::Value::Compound(tag)) => int_of(tag, MARKER).unwrap_or(0) as u32,
                _ => 0,
            };
            Box::new(CountingState {
                ticks,
                lifetime: self.lifetime,
                order: self.order.clone(),
                replacement: self.replacement,
            })
        }

        fn nbt_is_active(&self, nbt: &nbtx::Value, _ctx: &BlockEntityContext) -> bool {
            matches!(nbt, nbtx::Value::Compound(tag) if int_of(tag, MARKER).is_some_and(|ticks| (ticks as u32) < self.lifetime))
        }
    }

    impl BlockEntityState for CountingState {
        fn tick(&mut self, ctx: &BlockEntityContext) -> BlockEntityOutcome {
            self.ticks += 1;
            self.order.lock().unwrap().push(ctx.position);
            BlockEntityOutcome {
                dirty: true,
                replace_block: self.replacement.take(),
                changed: BlockEntityChanges::default(),
                sounds: if self.ticks == self.lifetime {
                    vec![BlockEntitySound { name: "test.done", data: -1 }]
                } else {
                    Vec::new()
                },
            }
        }

        fn is_active(&self) -> bool {
            self.ticks < self.lifetime
        }

        fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value {
            let mut tag = ctx
                .blocks
                .component::<BlockEntityComponent>(ctx.block_id)
                .unwrap()
                .base_tag(ctx.position.x, ctx.position.y, ctx.position.z);
            tag.insert(MARKER.into(), nbtx::Value::Int(self.ticks as i32));
            nbtx::Value::Compound(tag)
        }

        fn drops(&self) -> Vec<ItemStack> {
            Vec::new()
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    struct Fixture {
        level: Dimension,
        blocks: BlockRegistry,
        items: ItemRegistry,
        recipes: RecipeRegistry,
        behaviors: BlockEntityBehaviors,
        store: ActiveBlockEntities,
        order: Arc<Mutex<Vec<IVec3>>>,
    }

    impl Fixture {
        fn new(activation: Activation, lifetime: u32, replacement: Option<&str>) -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
            let recipes = RecipeRegistry::vanilla(&items);
            let level = flat_dimension(&blocks);
            let order = Arc::new(Mutex::new(Vec::new()));
            let replacement = replacement.map(|identifier| blocks.get_block_id(identifier).expect(identifier));
            let mut behaviors = BlockEntityBehaviors::default();
            behaviors.register(
                "Furnace",
                Arc::new(Counting {
                    activation,
                    lifetime,
                    order: order.clone(),
                    replacement,
                }),
            );
            Self {
                level,
                blocks,
                items,
                recipes,
                behaviors,
                store: ActiveBlockEntities::default(),
                order,
            }
        }

        fn place(&mut self, position: IVec3, ticks: i32) {
            let furnace = self.blocks.get_block_id("minecraft:furnace").unwrap();
            let dimension = &mut self.level;
            assert!(dimension.set_block(position.into(), 0, furnace));
            let mut tag = self.blocks.component::<BlockEntityComponent>(furnace).unwrap().base_tag(position.x, position.y, position.z);
            tag.insert(MARKER.into(), nbtx::Value::Int(ticks));
            dimension.set_block_entity(position.into(), nbtx::Value::Compound(tag));
        }

        fn track(&mut self) {
            let env = BlockEntityEnv {
                blocks: &self.blocks,
                items: &self.items,
                recipes: &self.recipes,
                level: &self.level,
                behaviors: &self.behaviors,
            };
            track_chunks(&mut self.store, env, std::iter::once(&self.level));
        }

        fn tick(&mut self) {
            self.order.lock().unwrap().clear();
            tick_entries(&mut self.store, &mut self.level, &self.blocks, &self.items, &self.recipes, &mut |level, key, block| {
                level.dimension_mut(key.dimension).unwrap().set_block(key.position.into(), 0, block);
            });
        }

        fn key(position: IVec3) -> BlockEntityKey {
            BlockEntityKey::new(DimensionId(0), position)
        }

        fn stored_ticks(&self, position: IVec3) -> Option<i32> {
            match self.level.get_block_entity(position.into()) {
                Some(nbtx::Value::Compound(tag)) => int_of(tag, MARKER),
                _ => None,
            }
        }
    }

    #[test]
    fn entities_tick_in_dimension_then_coordinate_order_whatever_the_insertion_order() {
        let positions = [IVec3::new(5, 10, 1), IVec3::new(5, 9, 7), IVec3::new(1, 12, 2), IVec3::new(5, 9, 3)];
        let expected = vec![IVec3::new(1, 12, 2), IVec3::new(5, 9, 3), IVec3::new(5, 9, 7), IVec3::new(5, 10, 1)];
        for rotation in 0..positions.len() {
            let mut fixture = Fixture::new(Activation::Always, 100, None);
            for position in positions.iter().cycle().skip(rotation).take(positions.len()) {
                fixture.place(*position, 0);
            }
            fixture.track();
            fixture.tick();
            assert_eq!(*fixture.order.lock().unwrap(), expected);
        }
    }

    #[test]
    fn always_active_behaviours_are_activated_when_their_chunk_loads() {
        let mut fixture = Fixture::new(Activation::Always, 0, None);
        fixture.place(IVec3::new(2, 10, 2), 5);
        fixture.place(IVec3::new(3, 10, 3), 0);
        fixture.track();
        assert_eq!(fixture.store.len(), 2);
    }

    #[test]
    fn while_active_behaviours_are_only_activated_when_their_saved_state_is_active() {
        let mut fixture = Fixture::new(Activation::WhileActive, 10, None);
        let running = IVec3::new(2, 10, 2);
        fixture.place(running, 3);
        fixture.place(IVec3::new(3, 10, 3), 10);
        fixture.track();
        assert_eq!(fixture.store.len(), 1);
        assert!(fixture.store.contains(&Fixture::key(running)));
    }

    #[test]
    fn idle_entities_are_saved_and_removed_unless_pinned() {
        let mut fixture = Fixture::new(Activation::Always, 2, None);
        let free = IVec3::new(2, 10, 2);
        let pinned = IVec3::new(3, 10, 3);
        fixture.place(free, 0);
        fixture.place(pinned, 0);
        fixture.track();
        fixture.store.pin(Fixture::key(pinned));

        fixture.tick();
        assert_eq!(fixture.store.len(), 2);
        fixture.tick();
        assert_eq!(fixture.store.len(), 1);
        assert!(fixture.store.contains(&Fixture::key(pinned)));
        assert_eq!(fixture.stored_ticks(free), Some(2));

        fixture.store.replace_pins([]);
        fixture.tick();
        assert!(fixture.store.is_empty());
        assert_eq!(fixture.stored_ticks(pinned), Some(3));
    }

    #[test]
    fn removing_a_dimension_forgets_only_its_block_entities() {
        let mut fixture = Fixture::new(Activation::Always, 100, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        fixture.tick();
        assert!(fixture.store.contains(&Fixture::key(position)));
        assert_eq!(fixture.store.remove_dimension(DimensionId(1)), 0);
        assert_eq!(fixture.store.remove_dimension(DimensionId(0)), 1);
        assert!(fixture.store.is_empty());
    }

    #[test]
    fn dirty_state_is_persisted_to_the_chunk_block_entity() {
        let mut fixture = Fixture::new(Activation::Always, 100, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        for _ in 0..3 {
            fixture.tick();
        }
        assert_eq!(fixture.stored_ticks(position), Some(3));
        let state = fixture.store.state::<CountingState>(&Fixture::key(position)).unwrap();
        assert_eq!(state.ticks, 3);
    }

    #[test]
    fn active_state_is_written_for_chunks_that_are_about_to_unload() {
        let mut fixture = Fixture::new(Activation::Always, 100, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        for _ in 0..3 {
            fixture.tick();
        }
        let furnace = fixture.blocks.get_block_id("minecraft:furnace").unwrap();
        let stale = fixture.blocks.component::<BlockEntityComponent>(furnace).unwrap().base_tag(position.x, position.y, position.z);
        fixture.level.set_block_entity(position.into(), nbtx::Value::Compound(stale));
        persist_leaving(&fixture.store, &mut fixture.level, &fixture.blocks, &fixture.items, &fixture.recipes, |x, z| (x, z) == (1, 1));
        assert_eq!(fixture.stored_ticks(position), None);
        persist_leaving(&fixture.store, &mut fixture.level, &fixture.blocks, &fixture.items, &fixture.recipes, |x, z| (x, z) == (0, 0));
        assert_eq!(fixture.stored_ticks(position), Some(3));
    }

    #[test]
    fn a_sound_from_a_tick_is_reported_once_with_the_update() {
        let mut fixture = Fixture::new(Activation::Always, 2, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        let tick = |fixture: &mut Fixture| tick_entries(&mut fixture.store, &mut fixture.level, &fixture.blocks, &fixture.items, &fixture.recipes, &mut |_, _, _| {});

        assert!(tick(&mut fixture).is_empty());
        let updates = tick(&mut fixture);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].sounds, vec![BlockEntitySound { name: "test.done", data: -1 }]);
        assert!(tick(&mut fixture).is_empty());
    }

    #[test]
    fn edits_mark_the_entity_dirty_and_are_reported_once() {
        let mut fixture = Fixture::new(Activation::Always, 100, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        let editor = Entity::from_raw_u32(7).unwrap();
        fixture.store.mark_edited(Fixture::key(position), editor);

        let updates = tick_entries(&mut fixture.store, &mut fixture.level, &fixture.blocks, &fixture.items, &fixture.recipes, &mut |_, _, _| {});
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].editors, vec![editor]);
        let updates = tick_entries(&mut fixture.store, &mut fixture.level, &fixture.blocks, &fixture.items, &fixture.recipes, &mut |_, _, _| {});
        assert!(updates.is_empty());
    }

    #[test]
    fn a_replacement_block_is_applied_and_the_entity_keeps_running() {
        let mut fixture = Fixture::new(Activation::Always, 100, Some("minecraft:lit_furnace"));
        let position = IVec3::new(4, 10, 4);
        let lit = fixture.blocks.get_block_id("minecraft:lit_furnace").unwrap();
        fixture.place(position, 0);
        fixture.track();
        fixture.tick();
        assert_eq!(fixture.level.get_block(position.into(), 0), Some(lit));
        assert!(fixture.store.contains(&Fixture::key(position)));
    }

    #[test]
    fn an_entity_whose_block_is_gone_is_dropped_without_saving() {
        let mut fixture = Fixture::new(Activation::Always, 100, None);
        let position = IVec3::new(4, 10, 4);
        fixture.place(position, 0);
        fixture.track();
        let air = fixture.blocks.air();
        fixture.level.dimension_mut(DimensionId(0)).unwrap().set_block(position.into(), 0, air);
        fixture.tick();
        assert!(fixture.store.is_empty());
        assert!(fixture.order.lock().unwrap().is_empty());
    }

    #[test]
    fn grouping_by_key_keeps_the_order_within_each_key() {
        let first = BlockEntityKey::new(DimensionId(0), IVec3::new(1, 2, 3));
        let second = BlockEntityKey::new(DimensionId(0), IVec3::new(4, 5, 6));
        let grouped = group_by_key([(first, 'a'), (second, 'b'), (first, 'c')].into_iter());
        assert_eq!(grouped[&first], vec!['a', 'c']);
        assert_eq!(grouped[&second], vec!['b']);
        assert_eq!(grouped.len(), 2);
    }
}
