use crate::Tick;
use crate::actor::item::spawn_item;
use crate::block::component::furnace_component::{FurnaceComponent, FurnaceType};
use crate::block::state::block_state::BlockState;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::item::smelting::{SmeltGroup, SmeltingTable};
use crate::level::BlockUpdatedMessage;
use crate::level::generator::dimension::ChunkEvent;
use crate::level::level::Level;
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::network::BedrockProtocol;
use crate::network::handler::inventory::InventoryMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::player::inventory::Inventory;
use crate::player::persistence::{restore_slots, stored_slots};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::world::block::BlockBreakMessage;
use crate::world::container::{ContainerKey, OpenContainer, within_reach};
use crate::world::workbench::OpenWorkbench;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{ContainerOpenPacket, ContainerSetDataPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};

pub const FURNACE_WINDOW: ContainerID = ContainerID(4);
pub const FURNACE_SLOTS: usize = 3;
pub const INPUT_SLOT: usize = 0;
pub const FUEL_SLOT: usize = 1;
pub const OUTPUT_SLOT: usize = 2;

const SCAN_INTERVAL_TICKS: u32 = 20;
const PERSIST_INTERVAL_TICKS: u32 = 20;

const DATA_COOK_TIME: i32 = 0;
const DATA_BURN_TIME: i32 = 1;
const DATA_BURN_DURATION: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FurnaceKind {
    Furnace,
    BlastFurnace,
    Smoker,
}

impl FurnaceKind {
    pub const fn from_type(kind: FurnaceType) -> Self {
        match kind {
            FurnaceType::Furnace => Self::Furnace,
            FurnaceType::Blast => Self::BlastFurnace,
            FurnaceType::Smoker => Self::Smoker,
        }
    }

    pub fn entity_id(self) -> &'static str {
        match self {
            Self::Furnace => "Furnace",
            Self::BlastFurnace => "BlastFurnace",
            Self::Smoker => "Smoker",
        }
    }

    pub fn cook_ticks(self) -> i16 {
        match self {
            Self::Furnace => 200,
            Self::BlastFurnace | Self::Smoker => 100,
        }
    }

    pub fn container_type(self) -> ContainerType {
        match self {
            Self::Furnace => ContainerType::Furnace,
            Self::BlastFurnace => ContainerType::BlastFurnace,
            Self::Smoker => ContainerType::Smoker,
        }
    }

    pub fn smelts(self, group: SmeltGroup) -> bool {
        match self {
            Self::Furnace => true,
            Self::BlastFurnace => group == SmeltGroup::Ore,
            Self::Smoker => group == SmeltGroup::Food,
        }
    }

    pub fn slot_container(self, slot: usize) -> Option<ContainerEnumName> {
        match slot {
            INPUT_SLOT => Some(match self {
                Self::Furnace => ContainerEnumName::FurnaceIngredientContainer,
                Self::BlastFurnace => ContainerEnumName::BlastFurnaceIngredientContainer,
                Self::Smoker => ContainerEnumName::SmokerIngredientContainer,
            }),
            FUEL_SLOT => Some(ContainerEnumName::FurnaceFuelContainer),
            OUTPUT_SLOT => Some(ContainerEnumName::FurnaceResultContainer),
            _ => None,
        }
    }

    pub fn slot_of(self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        let index = (INPUT_SLOT..FURNACE_SLOTS).find(|index| self.slot_container(*index).is_some_and(|known| std::mem::discriminant(&known) == std::mem::discriminant(container)))?;

        (slot == 0 || slot == index).then_some(index)
    }
}

pub fn furnace_block(blocks: &BlockRegistry, block_id: i32) -> Option<(FurnaceKind, bool)> {
    let component = blocks.component::<FurnaceComponent>(block_id)?;
    Some((FurnaceKind::from_type(component.kind), component.lit))
}

#[cfg(test)]
pub fn furnace_block_id(blocks: &BlockRegistry, kind: FurnaceKind, lit: bool) -> Option<i32> {
    blocks
        .permutations()
        .filter_map(|permutation| blocks.component::<FurnaceComponent>(permutation.get_hash()))
        .find(|component| FurnaceKind::from_type(component.kind) == kind)
        .and_then(|component| blocks.get_block_id(component.identifier(lit)))
}

pub fn is_furnace(blocks: &BlockRegistry, block_id: i32) -> bool {
    furnace_block(blocks, block_id).is_some()
}

fn furnace_at(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> Option<FurnaceKind> {
    level
        .get_block(dimension, position.x, position.y, position.z, 0)
        .and_then(|block| furnace_block(blocks, block))
        .map(|(kind, _)| kind)
}

fn block_variant(blocks: &BlockRegistry, block_id: i32, lit: bool) -> Option<i32> {
    let identifier = blocks.component::<FurnaceComponent>(block_id)?.identifier(lit);
    let permutation = blocks.get_permutation(block_id)?;
    let states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (&**name, value.clone())).collect();

    blocks.get_block_id_with_states(identifier, &states)
}

pub fn accepts(kind: FurnaceKind, table: &SmeltingTable, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        INPUT_SLOT => table.recipe(stack.id).is_some_and(|recipe| kind.smelts(recipe.group)),
        FUEL_SLOT => table.fuel(stack.id).is_some(),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FurnaceChange {
    pub items: bool,
    pub progress: bool,
}

#[derive(Clone)]
pub struct FurnaceState {
    pub slots: Inventory,
    pub burn_time: i16,
    pub burn_duration: i16,
    pub cook_time: i16,
    cook_item: i16,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self::new()
    }
}

impl FurnaceState {
    pub fn new() -> Self {
        Self {
            slots: Inventory::new(FURNACE_SLOTS),
            burn_time: 0,
            burn_duration: 0,
            cook_time: 0,
            cook_item: 0,
        }
    }

    pub fn is_lit(&self) -> bool {
        self.burn_time > 0
    }

    fn stack(&self, slot: usize) -> ItemStack {
        self.slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
    }

    fn has_room_for(&self, output: &ItemStack, max_stack: &dyn Fn(i16) -> u16) -> bool {
        let held = self.stack(OUTPUT_SLOT);
        held.is_empty() || (held.is_same(output) && held.count + output.count <= max_stack(held.id))
    }

    fn ignite(&mut self, table: &SmeltingTable) -> bool {
        let fuel_stack = self.stack(FUEL_SLOT);
        let Some(fuel) = (!fuel_stack.is_empty()).then(|| table.fuel(fuel_stack.id)).flatten() else {
            return false;
        };

        let ticks = i16::try_from(fuel.ticks).unwrap_or(i16::MAX);
        self.burn_time = ticks;
        self.burn_duration = ticks;
        let left = match (&fuel.remainder, fuel_stack.count) {
            (Some(remainder), 1) => remainder.clone(),
            _ => ItemStack {
                count: fuel_stack.count - 1,
                ..fuel_stack
            },
        };
        self.slots.set(FUEL_SLOT, left);
        true
    }

    fn finish(&mut self, output: &ItemStack) {
        let input = self.stack(INPUT_SLOT);
        self.slots.set(
            INPUT_SLOT,
            ItemStack {
                count: input.count.saturating_sub(1),
                ..input
            },
        );

        let held = self.stack(OUTPUT_SLOT);
        let produced = if held.is_empty() {
            output.clone()
        } else {
            ItemStack {
                count: held.count + output.count,
                ..held
            }
        };
        self.slots.set(OUTPUT_SLOT, produced);
    }

    pub fn tick(&mut self, kind: FurnaceKind, table: &SmeltingTable, max_stack: &dyn Fn(i16) -> u16) -> FurnaceChange {
        let before = (self.burn_time, self.burn_duration, self.cook_time);
        let mut items = false;
        self.burn_time = (self.burn_time - 1).max(0);

        let input = self.stack(INPUT_SLOT);
        let recipe = (!input.is_empty()).then(|| table.recipe(input.id)).flatten().filter(|recipe| kind.smelts(recipe.group));
        match recipe {
            Some(recipe) if self.has_room_for(&recipe.output, max_stack) => {
                if self.cook_item != input.id {
                    self.cook_item = input.id;
                    self.cook_time = 0;
                }
                if self.burn_time == 0 {
                    items |= self.ignite(table);
                }
                if self.is_lit() {
                    self.cook_time += 1;
                    if self.cook_time >= kind.cook_ticks() {
                        self.cook_time = 0;
                        self.finish(&recipe.output);
                        items = true;
                    }
                } else {
                    self.cook_time = (self.cook_time - 2).max(0);
                }
            }
            Some(_) if !self.is_lit() => self.cook_time = (self.cook_time - 2).max(0),
            Some(_) => {}
            None => self.cook_time = 0,
        }
        if !self.is_lit() {
            self.burn_duration = 0;
        }

        FurnaceChange {
            items,
            progress: before != (self.burn_time, self.burn_duration, self.cook_time),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenFurnace {
    pub window: ContainerID,
    pub dimension: i32,
    pub position: IVec3,
    pub kind: FurnaceKind,
}

impl OpenFurnace {
    pub fn key(&self) -> ContainerKey {
        ContainerKey::Block(self.dimension, self.position)
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenFurnaceRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Resource, Default)]
pub struct FurnaceStore {
    furnaces: HashMap<ContainerKey, FurnaceState>,
    edited: Vec<(ContainerKey, Entity)>,
    cursors: HashMap<i32, u64>,
    ticks: u32,
}

impl FurnaceStore {
    pub fn get(&self, key: &ContainerKey) -> Option<&FurnaceState> {
        self.furnaces.get(key)
    }

    pub fn inventory_mut(&mut self, key: &ContainerKey) -> Option<&mut Inventory> {
        self.furnaces.get_mut(key).map(|furnace| &mut furnace.slots)
    }

    pub fn mark_edited(&mut self, key: ContainerKey, by: Entity) {
        self.edited.push((key, by));
    }

    #[cfg(test)]
    pub fn forget_known_chunks(&mut self) {
        self.cursors.clear();
    }

    pub fn len(&self) -> usize {
        self.furnaces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.furnaces.is_empty()
    }
}

pub fn furnace_to_nbt(position: IVec3, kind: FurnaceKind, state: &FurnaceState, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    let mut tag = nbtx::Compound::new();
    tag.insert("id".into(), nbtx::Value::String(kind.entity_id().into()));
    tag.insert("x".into(), nbtx::Value::Int(position.x));
    tag.insert("y".into(), nbtx::Value::Int(position.y));
    tag.insert("z".into(), nbtx::Value::Int(position.z));
    tag.insert("isMovable".into(), nbtx::Value::Byte(1));
    tag.insert("BurnTime".into(), nbtx::Value::Short(state.burn_time));
    tag.insert("BurnDuration".into(), nbtx::Value::Short(state.burn_duration));
    tag.insert("CookTime".into(), nbtx::Value::Short(state.cook_time));
    tag.insert("Items".into(), slots_to_nbt(&stored_slots(&state.slots, items, blocks)));
    nbtx::Value::Compound(tag)
}

fn short_of(tag: &nbtx::Compound, key: &str) -> i16 {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Short(value)) => (*value).max(0),
        _ => 0,
    }
}

fn int_of(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

pub fn furnace_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry, level: &Level) -> FurnaceState {
    let mut state = FurnaceState::new();
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut state.slots, items, level);
        state.burn_time = short_of(tag, "BurnTime");
        state.burn_duration = short_of(tag, "BurnDuration").max(state.burn_time);
        state.cook_time = short_of(tag, "CookTime");
        state.cook_item = state.slots.get(INPUT_SLOT).map_or(0, |stack| stack.id);
    }
    state
}

fn load_furnace(level: &Level, items: &ItemRegistry, dimension: i32, position: IVec3) -> FurnaceState {
    level
        .dimension(dimension)
        .and_then(|dimension| dimension.get_block_entity(position.x, position.y, position.z))
        .map_or_else(FurnaceState::new, |nbt| furnace_from_nbt(nbt, items, level))
}

fn save_furnace(level: &mut Level, blocks: &BlockRegistry, items: &ItemRegistry, key: ContainerKey, kind: FurnaceKind, state: &FurnaceState) {
    let ContainerKey::Block(dimension, position) = key else { return };
    if let Some(dimension) = level.dimension_mut(dimension) {
        dimension.set_block_entity(position.x, position.y, position.z, furnace_to_nbt(position, kind, state, items, blocks));
    }
}

fn slot_packet(session: &mut Session, window: ContainerID, kind: FurnaceKind, state: &FurnaceState, slot: usize) {
    let Some(container) = kind.slot_container(slot) else { return };
    let item = state.stack(slot);
    session.send(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName { container, dynamic_id: None }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| state.slots.stack_id(slot))),
        }
        .into(),
    ));
}

pub fn send_furnace_slots(session: &mut Session, window: ContainerID, kind: FurnaceKind, state: &FurnaceState) {
    for slot in INPUT_SLOT..FURNACE_SLOTS {
        slot_packet(session, window, kind, state, slot);
    }
}

fn send_furnace_data(session: &mut Session, window: ContainerID, state: &FurnaceState) {
    for (id, value) in [(DATA_COOK_TIME, state.cook_time), (DATA_BURN_TIME, state.burn_time), (DATA_BURN_DURATION, state.burn_duration)] {
        session.send(BedrockProtocol::ContainerSetDataPacket(
            ContainerSetDataPacket {
                container_id: window,
                id,
                value: i32::from(value),
            }
            .into(),
        ));
    }
}

pub fn send_furnace_open(session: &mut Session, actor: &ActorId, open: &OpenFurnace, state: &FurnaceState) {
    session.send(BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id: open.window,
            container_type: open.kind.container_type(),
            position: NetworkBlockPosition {
                x: open.position.x,
                y: open.position.y,
                z: open.position.z,
            },
            target_actor_id: ActorUniqueID(actor.unique_id),
        }
        .into(),
    ));
    send_furnace_slots(session, open.window, open.kind, state);
    send_furnace_data(session, open.window, state);
}

type Opening = (
    Entity,
    &'static mut Session,
    &'static Transform,
    &'static ChunkView,
    &'static ActorId,
    Has<Dead>,
    Has<OpenContainer>,
    Has<OpenWorkbench>,
    Has<OpenFurnace>,
);

#[derive(SystemParam)]
pub struct OpenFurnacesParams<'w, 's> {
    requests: MessageReader<'w, 's, OpenFurnaceRequest>,
    level: Res<'w, Level>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    store: ResMut<'w, FurnaceStore>,
    players: Query<'w, 's, Opening>,
    commands: Commands<'w, 's>,
    inventory_writer: MessageWriter<'w, InventoryMessage>,
}

pub fn open_furnaces(params: OpenFurnacesParams) {
    let OpenFurnacesParams {
        mut requests,
        level,
        blocks,
        items,
        mut store,
        mut players,
        mut commands,
        mut inventory_writer,
    } = params;
    for request in requests.read() {
        let Ok((entity, mut session, transform, view, actor, dead, chest_open, workbench_open, furnace_open)) = players.get_mut(request.entity) else {
            continue;
        };
        let (dimension, position) = (request.dimension, request.position);
        let kind = furnace_at(&level, &blocks, dimension, position);
        let valid = !dead && !chest_open && !workbench_open && !furnace_open && session.get_state() == SessionState::Play && view.dimension == dimension && within_reach(transform, position);
        let Some(kind) = kind.filter(|_| valid) else {
            continue;
        };

        let open = OpenFurnace {
            window: FURNACE_WINDOW,
            dimension,
            position,
            kind,
        };
        let state = store.furnaces.entry(open.key()).or_insert_with(|| load_furnace(&level, &items, dimension, position));
        send_furnace_open(&mut session, actor, &open, state);
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type FurnaceViewer = (Entity, &'static mut Session, &'static Transform, &'static ChunkView, Has<Dead>, &'static OpenFurnace);

pub fn close_unreachable_furnaces(mut players: Query<FurnaceViewer>, level: Res<Level>, blocks: Res<BlockRegistry>, mut commands: Commands, mut inventory_writer: MessageWriter<InventoryMessage>) {
    for (entity, mut session, transform, view, dead, open) in &mut players {
        let reachable = !dead && view.dimension == open.dimension && within_reach(transform, open.position) && furnace_at(&level, &blocks, open.dimension, open.position) == Some(open.kind);
        if reachable {
            continue;
        }

        session.send(BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id: open.window,
                container_type: open.kind.container_type(),
                server_initiated_close: true,
            }
            .into(),
        ));
        commands.entity(entity).remove::<OpenFurnace>();
        inventory_writer.write(InventoryMessage::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

#[derive(SystemParam)]
pub struct DropBrokenFurnacesParams<'w, 's> {
    reader: MessageReader<'w, 's, BlockBreakMessage>,
    views: Query<'w, 's, &'static ChunkView>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    store: ResMut<'w, FurnaceStore>,
    level: ResMut<'w, Level>,
    server_state: ResMut<'w, ServerState>,
    commands: Commands<'w, 's>,
}

pub fn drop_broken_furnaces(params: DropBrokenFurnacesParams) {
    let DropBrokenFurnacesParams {
        mut reader,
        views,
        blocks,
        items,
        mut store,
        mut level,
        mut server_state,
        mut commands,
    } = params;
    for message in reader.read() {
        if !is_furnace(&blocks, message.block_id) {
            continue;
        }
        let Ok(view) = views.get(message.entity) else { continue };
        let (dimension, position) = (view.dimension, message.position);

        let state = store
            .furnaces
            .remove(&ContainerKey::Block(dimension, position))
            .unwrap_or_else(|| load_furnace(&level, &items, dimension, position));
        store.edited.retain(|(key, _)| *key != ContainerKey::Block(dimension, position));
        if let Some(dimension) = level.dimension_mut(dimension) {
            dimension.remove_block_entity(position.x, position.y, position.z);
        }

        for stack in state.slots.slots().iter().filter(|stack| !stack.is_empty()) {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack.clone()), position.as_vec3() + Vec3::splat(0.5), dimension);
        }
    }
}

fn chunk_key(dimension: i32, position: IVec3) -> (i32, i32, i32) {
    (dimension, position.x >> 4, position.z >> 4)
}

fn burning_furnaces(chunk: &chorus_level::chunk::Chunk) -> impl Iterator<Item = IVec3> + '_ {
    chunk.block_entities().iter().filter_map(|entity| {
        let nbtx::Value::Compound(tag) = &entity.data else { return None };
        (short_of(tag, "BurnTime") > 0).then_some(())?;
        Some(IVec3::new(int_of(tag, "x")?, int_of(tag, "y")?, int_of(tag, "z")?))
    })
}

pub fn track_loaded_furnaces(level: Res<Level>, items: Res<ItemRegistry>, mut store: ResMut<FurnaceStore>) {
    store.ticks = store.ticks.wrapping_add(1);
    let full_scan_due = store.ticks % SCAN_INTERVAL_TICKS == 1;

    let mut found = Vec::new();
    let mut unloaded: HashSet<(i32, i32, i32)> = HashSet::new();
    for dimension in level.dimensions() {
        let id = dimension.id();
        let known_cursor = store.cursors.get(&id).copied();
        match dimension.chunk_events_since(known_cursor.unwrap_or(0)) {
            Some(events) => {
                for event in events {
                    match *event {
                        ChunkEvent::Loaded(x, z) => {
                            if let Some(chunk) = dimension.get_chunk(x, z) {
                                found.extend(burning_furnaces(chunk).map(|position| (id, position)));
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
                    found.extend(burning_furnaces(chunk).map(|position| (id, position)));
                }
            }
        }
        store.cursors.insert(id, dimension.chunk_event_cursor());
    }

    if !unloaded.is_empty() {
        store
            .furnaces
            .retain(|key, _| !matches!(*key, ContainerKey::Block(dimension, position) if unloaded.contains(&chunk_key(dimension, position))));
    }
    for (dimension, position) in found {
        if level.dimension(dimension).and_then(|dimension| dimension.get_chunk(position.x >> 4, position.z >> 4)).is_none() {
            continue;
        }
        store
            .furnaces
            .entry(ContainerKey::Block(dimension, position))
            .or_insert_with(|| load_furnace(&level, &items, dimension, position));
    }
}

fn sorted_keys<V>(furnaces: &HashMap<ContainerKey, V>) -> Vec<ContainerKey> {
    let mut keys: Vec<ContainerKey> = furnaces.keys().copied().collect();
    keys.sort_by_key(|key| match *key {
        ContainerKey::Block(dimension, position) => Some((dimension, position.x, position.y, position.z)),
        ContainerKey::Ender(_) => None,
    });
    keys
}

fn group_by_key<T>(entries: impl Iterator<Item = (ContainerKey, T)>) -> HashMap<ContainerKey, Vec<T>> {
    let mut grouped: HashMap<ContainerKey, Vec<T>> = HashMap::new();
    for (key, value) in entries {
        grouped.entry(key).or_default().push(value);
    }
    grouped
}

pub fn tick_furnaces(
    mut store: ResMut<FurnaceStore>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    viewers: Query<(Entity, &OpenFurnace)>,
    mut sessions: Query<&mut Session>,
    mut block_writer: MessageWriter<BlockUpdatedMessage>,
) {
    let max_stack = |id: i16| items.max_stack_size(id);
    let edits = std::mem::take(&mut store.edited);
    let persist_due = store.ticks.is_multiple_of(PERSIST_INTERVAL_TICKS);
    let keys = sorted_keys(&store.furnaces);
    let viewers_by_key = group_by_key(viewers.iter().map(|(viewer, open)| (open.key(), (viewer, open.window))));
    let editors_by_key = group_by_key(edits.iter().copied());
    let no_viewers = Vec::new();
    let no_editors = Vec::new();

    for key in keys {
        let ContainerKey::Block(dimension, position) = key else { continue };
        let block = level.get_block(dimension, position.x, position.y, position.z, 0);
        let Some((kind, lit_block, block_id)) = block.and_then(|block| furnace_block(&blocks, block).map(|(kind, lit)| (kind, lit, block))) else {
            store.furnaces.remove(&key);
            continue;
        };
        let Some(state) = store.furnaces.get_mut(&key) else { continue };

        let change = state.tick(kind, items.smelting(), &max_stack);
        let lit = state.is_lit();
        let mut dirty = change.items || editors_by_key.contains_key(&key) || (lit && persist_due);
        if lit != lit_block
            && let Some(variant) = block_variant(&blocks, block_id, lit)
        {
            level.set_block(dimension, position.x, position.y, position.z, 0, variant, &mut block_writer);
            dirty = true;
        }

        let watching = viewers_by_key.get(&key).unwrap_or(&no_viewers);
        let editors = editors_by_key.get(&key).unwrap_or(&no_editors);
        for (viewer, window) in watching {
            let Ok(mut session) = sessions.get_mut(*viewer) else { continue };
            let edited_by_viewer = editors.contains(viewer);
            if change.items || (!edited_by_viewer && !editors.is_empty()) {
                send_furnace_slots(&mut session, *window, kind, state);
            }
            if change.progress {
                send_furnace_data(&mut session, *window, state);
            }
        }

        let idle = watching.is_empty() && !lit;
        if dirty || idle {
            save_furnace(&mut level, &blocks, &items, key, kind, state);
        }
        if idle {
            store.furnaces.remove(&key);
        }
    }
}

pub struct FurnacePlugin;

impl Plugin for FurnacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FurnaceStore>().add_message::<OpenFurnaceRequest>().add_systems(
            Tick,
            (drop_broken_furnaces, track_loaded_furnaces, tick_furnaces, close_unreachable_furnaces, open_furnaces)
                .chain()
                .in_set(GameSet::Actors),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::smelting::{Fuel, SmeltingRecipe};

    const IRON_ORE: i16 = 1;
    const IRON: i16 = 2;
    const BEEF: i16 = 3;
    const STEAK: i16 = 4;
    const SAND: i16 = 5;
    const GLASS: i16 = 6;
    const COAL: i16 = 7;
    const STICK: i16 = 8;
    const LAVA: i16 = 9;
    const BUCKET: i16 = 10;

    fn stack(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    fn table() -> SmeltingTable {
        let mut table = SmeltingTable::default();
        for (input, output, group) in [(IRON_ORE, IRON, SmeltGroup::Ore), (BEEF, STEAK, SmeltGroup::Food), (SAND, GLASS, SmeltGroup::Misc)] {
            table.insert_recipe(input, SmeltingRecipe { group, output: stack(output, 1) });
        }
        table.insert_fuel(COAL, Fuel { ticks: 1600, remainder: None });
        table.insert_fuel(STICK, Fuel { ticks: 100, remainder: None });
        table.insert_fuel(
            LAVA,
            Fuel {
                ticks: 20000,
                remainder: Some(stack(BUCKET, 1)),
            },
        );
        table
    }

    fn loaded(input: ItemStack, fuel: ItemStack) -> FurnaceState {
        let mut state = FurnaceState::new();
        state.slots.set(INPUT_SLOT, input);
        state.slots.set(FUEL_SLOT, fuel);
        state
    }

    fn run(state: &mut FurnaceState, kind: FurnaceKind, ticks: usize) {
        let table = table();
        for _ in 0..ticks {
            state.tick(kind, &table, &|_| 64);
        }
    }

    fn count(state: &FurnaceState, slot: usize) -> u16 {
        state.stack(slot).count
    }

    #[test]
    fn furnaces_are_visited_in_dimension_then_coordinate_order_whatever_the_insertion_order() {
        let positions = [
            (0, IVec3::new(5, 64, 1)),
            (-1, IVec3::new(9, 10, 9)),
            (0, IVec3::new(5, 63, 7)),
            (0, IVec3::new(-3, 70, 2)),
            (1, IVec3::new(0, 0, 0)),
        ];
        let expected = vec![
            (-1, IVec3::new(9, 10, 9)),
            (0, IVec3::new(-3, 70, 2)),
            (0, IVec3::new(5, 63, 7)),
            (0, IVec3::new(5, 64, 1)),
            (1, IVec3::new(0, 0, 0)),
        ];
        for rotation in 0..positions.len() {
            let mut map = HashMap::new();
            for (dimension, position) in positions.iter().cycle().skip(rotation).take(positions.len()) {
                map.insert(ContainerKey::Block(*dimension, *position), ());
            }
            let order: Vec<(i32, IVec3)> = sorted_keys(&map)
                .into_iter()
                .map(|key| match key {
                    ContainerKey::Block(dimension, position) => (dimension, position),
                    ContainerKey::Ender(_) => unreachable!(),
                })
                .collect();
            assert_eq!(order, expected);
        }
    }

    #[test]
    fn grouping_by_key_keeps_the_order_within_each_key() {
        let first = ContainerKey::Block(0, IVec3::new(1, 2, 3));
        let second = ContainerKey::Block(0, IVec3::new(4, 5, 6));
        let grouped = group_by_key([(first, 'a'), (second, 'b'), (first, 'c')].into_iter());
        assert_eq!(grouped[&first], vec!['a', 'c']);
        assert_eq!(grouped[&second], vec!['b']);
        assert_eq!(grouped.len(), 2);
    }

    #[test]
    fn a_furnace_smelts_an_item_in_two_hundred_ticks() {
        let mut state = loaded(stack(IRON_ORE, 2), stack(COAL, 1));

        run(&mut state, FurnaceKind::Furnace, 199);
        assert_eq!(count(&state, OUTPUT_SLOT), 0);
        assert!(state.is_lit());
        assert_eq!(count(&state, FUEL_SLOT), 0);

        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.stack(OUTPUT_SLOT), stack(IRON, 1));
        assert_eq!(count(&state, INPUT_SLOT), 1);
        assert_eq!(state.cook_time, 0);
    }

    #[test]
    fn blast_furnaces_and_smokers_cook_twice_as_fast_but_only_their_group() {
        let mut blast = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut blast, FurnaceKind::BlastFurnace, 100);
        assert_eq!(count(&blast, OUTPUT_SLOT), 1);

        let mut refused = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut refused, FurnaceKind::BlastFurnace, 300);
        assert_eq!(count(&refused, OUTPUT_SLOT), 0);
        assert!(!refused.is_lit());
        assert_eq!(count(&refused, FUEL_SLOT), 1);

        let mut smoker = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut smoker, FurnaceKind::Smoker, 100);
        assert_eq!(smoker.stack(OUTPUT_SLOT), stack(STEAK, 1));

        let mut sand = loaded(stack(SAND, 1), stack(COAL, 1));
        run(&mut sand, FurnaceKind::Smoker, 300);
        assert_eq!(count(&sand, OUTPUT_SLOT), 0);
    }

    #[test]
    fn fuel_burns_for_its_duration_and_the_next_piece_is_taken_when_it_runs_out() {
        let mut state = loaded(stack(IRON_ORE, 5), stack(STICK, 2));

        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!((state.burn_time, state.burn_duration), (100, 100));
        assert_eq!(count(&state, FUEL_SLOT), 1);

        run(&mut state, FurnaceKind::Furnace, 100);
        assert_eq!(count(&state, FUEL_SLOT), 0);
        assert_eq!(state.burn_duration, 100);
        assert!(state.is_lit());

        run(&mut state, FurnaceKind::Furnace, 120);
        assert!(!state.is_lit());
        assert_eq!(state.burn_duration, 0);
        assert_eq!(count(&state, OUTPUT_SLOT), 1);
    }

    #[test]
    fn a_furnace_without_fuel_or_input_does_nothing() {
        let mut no_fuel = loaded(stack(IRON_ORE, 1), ItemStack::air());
        run(&mut no_fuel, FurnaceKind::Furnace, 50);
        assert_eq!((no_fuel.burn_time, no_fuel.cook_time), (0, 0));

        let mut no_input = loaded(ItemStack::air(), stack(COAL, 1));
        run(&mut no_input, FurnaceKind::Furnace, 50);
        assert_eq!(count(&no_input, FUEL_SLOT), 1);

        let mut not_fuel = loaded(stack(IRON_ORE, 1), stack(IRON, 4));
        run(&mut not_fuel, FurnaceKind::Furnace, 50);
        assert!(!not_fuel.is_lit());
    }

    #[test]
    fn a_full_or_different_output_stops_smelting() {
        let mut full = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        full.slots.set(OUTPUT_SLOT, stack(IRON, 64));
        run(&mut full, FurnaceKind::Furnace, 300);
        assert_eq!(count(&full, INPUT_SLOT), 1);
        assert_eq!(count(&full, FUEL_SLOT), 1);

        let mut other = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        other.slots.set(OUTPUT_SLOT, stack(GLASS, 1));
        run(&mut other, FurnaceKind::Furnace, 300);
        assert_eq!(count(&other, INPUT_SLOT), 1);

        let mut stacking = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        stacking.slots.set(OUTPUT_SLOT, stack(IRON, 10));
        run(&mut stacking, FurnaceKind::Furnace, 200);
        assert_eq!(count(&stacking, OUTPUT_SLOT), 11);
    }

    #[test]
    fn changing_the_input_resets_the_progress() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut state, FurnaceKind::Furnace, 150);
        assert_eq!(state.cook_time, 150);

        state.slots.set(INPUT_SLOT, stack(SAND, 1));
        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.cook_time, 1);

        state.slots.set(INPUT_SLOT, ItemStack::air());
        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.cook_time, 0);
    }

    #[test]
    fn progress_cools_down_when_the_fire_is_out() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(STICK, 1));
        run(&mut state, FurnaceKind::Furnace, 101);
        assert_eq!(state.cook_time, 98);
        assert!(!state.is_lit());

        run(&mut state, FurnaceKind::Furnace, 10);
        assert_eq!(state.cook_time, 78);
    }

    #[test]
    fn burning_a_container_fuel_leaves_the_container_behind() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(LAVA, 1));
        run(&mut state, FurnaceKind::Furnace, 1);

        assert_eq!(state.stack(FUEL_SLOT), stack(BUCKET, 1));
        assert!(state.is_lit());
    }

    #[test]
    fn only_smeltable_inputs_and_fuels_are_accepted() {
        let table = table();
        assert!(accepts(FurnaceKind::Furnace, &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(!accepts(FurnaceKind::BlastFurnace, &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(accepts(FurnaceKind::Smoker, &table, INPUT_SLOT, &stack(BEEF, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, INPUT_SLOT, &stack(COAL, 1)));
        assert!(accepts(FurnaceKind::Furnace, &table, FUEL_SLOT, &stack(COAL, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, FUEL_SLOT, &stack(SAND, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, OUTPUT_SLOT, &stack(GLASS, 1)));
    }

    #[test]
    fn container_names_map_onto_furnace_slots() {
        let kind = FurnaceKind::BlastFurnace;
        assert_eq!(kind.slot_of(&ContainerEnumName::BlastFurnaceIngredientContainer, 0), Some(INPUT_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceFuelContainer, 1), Some(FUEL_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceFuelContainer, 0), Some(FUEL_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceResultContainer, 2), Some(OUTPUT_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceResultContainer, 1), None);
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceIngredientContainer, 0), None);
        assert_eq!(FurnaceKind::Smoker.slot_of(&ContainerEnumName::SmokerIngredientContainer, 0), Some(INPUT_SLOT));
    }

    #[test]
    fn block_identifiers_map_to_kinds_and_lit_state() {
        let (_, blocks) = registries();
        let furnace = |identifier: &str| furnace_block(&blocks, blocks.get_block_id(identifier).unwrap());
        assert_eq!(furnace("minecraft:furnace"), Some((FurnaceKind::Furnace, false)));
        assert_eq!(furnace("minecraft:lit_smoker"), Some((FurnaceKind::Smoker, true)));
        assert_eq!(furnace("minecraft:lit_blast_furnace"), Some((FurnaceKind::BlastFurnace, true)));
        assert_eq!(furnace("minecraft:chest"), None);
    }

    fn registries() -> (ItemRegistry, BlockRegistry) {
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        (world.remove_resource::<ItemRegistry>().expect("item registry inserted"), blocks)
    }

    #[test]
    fn furnace_nbt_roundtrips_items_and_progress() {
        let (items, blocks) = registries();
        let coal = items.get("minecraft:coal").unwrap();
        let ore = items.get("minecraft:iron_ore").unwrap();
        let mut state = FurnaceState::new();
        state.slots.set(
            INPUT_SLOT,
            ItemStack {
                id: ore,
                count: 5,
                ..ItemStack::default()
            },
        );
        state.slots.set(
            FUEL_SLOT,
            ItemStack {
                id: coal,
                count: 3,
                ..ItemStack::default()
            },
        );
        state.burn_time = 900;
        state.burn_duration = 1600;
        state.cook_time = 42;

        let nbt = furnace_to_nbt(IVec3::new(4, 70, -2), FurnaceKind::Smoker, &state, &items, &blocks);
        let bytes = nbtx::to_le_bytes(&nbt).expect("serializes");
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).expect("deserializes");
        let restored = furnace_from_nbt(&decoded, &items, &Level::in_memory("test", 0));

        assert_eq!(restored.slots.slots(), state.slots.slots());
        assert_eq!((restored.burn_time, restored.burn_duration, restored.cook_time), (900, 1600, 42));
        let nbtx::Value::Compound(tag) = &decoded else { panic!("compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Smoker".into())));
        assert_eq!(int_of(tag, "y"), Some(70));
    }

    #[test]
    fn lit_and_unlit_blocks_keep_their_facing() {
        let (_, blocks) = registries();
        let unlit = blocks.get_block_id("minecraft:furnace").unwrap();
        let lit = block_variant(&blocks, unlit, true).unwrap();
        assert_eq!(furnace_block(&blocks, lit), Some((FurnaceKind::Furnace, true)));
        assert_eq!(block_variant(&blocks, lit, false), Some(unlit));

        let east = blocks
            .get_block_id_with_states("minecraft:smoker", &[("minecraft:cardinal_direction", BlockState::Enum("east".into()))])
            .unwrap();
        let lit_east = block_variant(&blocks, east, true).unwrap();
        assert_ne!(lit_east, lit);
        assert_eq!(block_variant(&blocks, lit_east, false), Some(east));
    }
}
