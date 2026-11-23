use crate::Tick;
use crate::actor::item::spawn_item;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::inventory_component::{InventoryComponent, InventoryOpening, InventoryPlacement, InventoryWindow};
use crate::block::state::block_state::BlockState;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::level::{BlockUpdatedMessage, DimensionId};
use crate::network::BedrockProtocol;
use crate::network::handler::inventory::{InventoryMessage, send_inventory};
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::player::inventory::{EnderChest, Inventory};
use crate::player::persistence::{restore_slots, stored_slots};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::world::bed::direction_from_yaw;
use crate::world::block::{BlockBreakMessage, BlockPlaceMessage};

use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{BlockActorDataPacket, BlockEventPacket, ContainerOpenPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::HashMap;

pub const CHEST_SIZE: usize = InventoryComponent::chest().slots as usize;
pub const DOUBLE_CHEST_SIZE: usize = CHEST_SIZE * 2;
pub const CONTAINER_WINDOW: ContainerID = ContainerID(2);
pub const CONTAINER_REACH: f32 = 8.0;

const LID_EVENT: i32 = 1;
const CARDINAL_DIRECTION: &str = "minecraft:cardinal_direction";
const FACING_DIRECTION: &str = "facing_direction";
const OPEN_BIT: &str = "open_bit";
const CARDINALS: [&str; 4] = ["south", "west", "north", "east"];
const STEEP_PITCH: f32 = 45.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerKind {
    block: i32,
    component: InventoryComponent,
    entity: &'static str,
}

impl ContainerKind {
    pub fn of(blocks: &BlockRegistry, block: i32) -> Option<Self> {
        let component = blocks.component::<InventoryComponent>(block).filter(|component| component.is_open_storage())?;
        let entity = blocks.component::<BlockEntityComponent>(block)?.id;
        let definition = blocks.get_block_id(blocks.get_permutation(block)?.get_identifier())?;
        Some(Self {
            block: definition,
            component: *component,
            entity,
        })
    }

    pub fn block_entity_id(self) -> &'static str {
        self.entity
    }

    pub fn slots(self) -> usize {
        self.component.slots as usize
    }

    pub fn window_type(self) -> ContainerType {
        match self.component.window {
            InventoryWindow::Chest => ContainerType::Container,
            InventoryWindow::Hopper => ContainerType::Hopper,
            InventoryWindow::Dropper => ContainerType::Dropper,
            InventoryWindow::Dispenser => ContainerType::Dispenser,
        }
    }

    pub fn pairs(self) -> bool {
        self.component.pairs
    }

    pub fn has_lid(self) -> bool {
        self.component.opening == InventoryOpening::Lid
    }

    pub fn opens_by_state(self) -> bool {
        self.component.opening == InventoryOpening::OpenBit
    }

    pub fn is_personal(self) -> bool {
        self.component.personal
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerKey {
    Block(i32, IVec3),
    Ender(Entity),
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenContainer {
    pub window: ContainerID,
    pub dimension: i32,
    pub position: IVec3,
    pub key: ContainerKey,
    pub kind: ContainerKind,
}

impl OpenContainer {
    pub fn key(&self) -> ContainerKey {
        self.key
    }

    fn at(&self, dimension: i32, position: IVec3) -> bool {
        self.dimension == dimension && self.position == position
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenContainerRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ContainerClosedMessage {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEventMessage {
    pub dimension_id: i32,
    pub position: IVec3,
    pub event_type: i32,
    pub value: i32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEntityChangedMessage {
    pub dimension_id: i32,
    pub position: IVec3,
}

/// Containers that someone has open. The chunk's block entity list is the persistent copy of a
/// block container: it is read from there when first opened and written back after every change.
/// An ender chest lives in its owner's `EnderChest` component instead.
#[derive(Resource, Default)]
pub struct ContainerStore {
    chests: HashMap<ContainerKey, Inventory>,
    changed: Vec<(ContainerKey, Entity)>,
}

impl ContainerStore {
    pub fn get(&self, key: &ContainerKey) -> Option<&Inventory> {
        self.chests.get(key)
    }

    pub fn get_mut(&mut self, key: &ContainerKey) -> Option<&mut Inventory> {
        self.chests.get_mut(key)
    }

    pub fn mark_changed(&mut self, key: ContainerKey, by: Entity) {
        self.changed.push((key, by));
    }
}

pub fn container_kind(blocks: &BlockRegistry, block_id: i32) -> Option<ContainerKind> {
    ContainerKind::of(blocks, block_id)
}

pub fn is_container(blocks: &BlockRegistry, block_id: i32) -> bool {
    container_kind(blocks, block_id).is_some()
}

fn kind_at(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> Option<ContainerKind> {
    level.get_block(dimension, position.x, position.y, position.z, 0).and_then(|block| container_kind(blocks, block))
}

pub(crate) fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChestPair {
    pub lead: bool,
    pub partner: IVec3,
}

pub fn chest_pair(nbt: &nbtx::Value) -> Option<ChestPair> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    let int = |key: &str| match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    };
    let lead = matches!(tag.get("pairlead".as_bytes()), Some(nbtx::Value::Byte(value)) if *value != 0);
    Some(ChestPair {
        lead,
        partner: IVec3::new(int("pairx")?, int("y")?, int("pairz")?),
    })
}

fn container_tag(kind: ContainerKind, position: IVec3) -> nbtx::Compound {
    let mut tag = nbtx::Compound::new();
    tag.insert("id".into(), nbtx::Value::String(kind.block_entity_id().into()));
    tag.insert("x".into(), nbtx::Value::Int(position.x));
    tag.insert("y".into(), nbtx::Value::Int(position.y));
    tag.insert("z".into(), nbtx::Value::Int(position.z));
    tag.insert("isMovable".into(), nbtx::Value::Byte(1));
    tag.insert("Findable".into(), nbtx::Value::Byte(0));
    tag
}

fn insert_pair(tag: &mut nbtx::Compound, pair: ChestPair) {
    tag.insert("pairlead".into(), nbtx::Value::Byte(pair.lead as i8));
    tag.insert("pairx".into(), nbtx::Value::Int(pair.partner.x));
    tag.insert("pairz".into(), nbtx::Value::Int(pair.partner.z));
}

pub fn container_to_nbt(kind: ContainerKind, position: IVec3, pair: Option<ChestPair>, inventory: &Inventory, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    let mut tag = container_tag(kind, position);
    let follower = pair.is_some_and(|pair| !pair.lead);
    let stored = if follower { Vec::new() } else { stored_slots(inventory, items, blocks) };
    tag.insert("Items".into(), slots_to_nbt(&stored));
    if let Some(pair) = pair {
        insert_pair(&mut tag, pair);
    }
    nbtx::Value::Compound(tag)
}

pub fn container_from_nbt(nbt: &nbtx::Value, size: usize, items: &ItemRegistry, level: &Level) -> Inventory {
    let mut inventory = Inventory::new(size);
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut inventory, items, level);
    }
    inventory
}

pub fn chest_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry, level: &Level) -> Inventory {
    container_from_nbt(nbt, CHEST_SIZE, items, level)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedContainer {
    pub kind: ContainerKind,
    pub lead: IVec3,
    pub follower: Option<IVec3>,
}

impl ResolvedContainer {
    pub fn size(&self) -> usize {
        if self.follower.is_some() { DOUBLE_CHEST_SIZE } else { self.kind.slots() }
    }

    pub fn positions(&self) -> impl Iterator<Item = IVec3> {
        std::iter::once(self.lead).chain(self.follower)
    }
}

fn adjacent(a: IVec3, b: IVec3) -> bool {
    a.y == b.y && (a.x - b.x).abs() + (a.z - b.z).abs() == 1
}

fn pair_at(level: &Level, dimension: i32, position: IVec3) -> Option<ChestPair> {
    level.dimension(dimension)?.get_block_entity(position.x, position.y, position.z).and_then(chest_pair)
}

fn broken_pair(level: &Level, blocks: &BlockRegistry, dimension: i32, kind: ContainerKind, position: IVec3) -> Option<ChestPair> {
    if !kind.pairs() {
        return None;
    }
    [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z].into_iter().map(|offset| position + offset).find_map(|neighbour| {
        let other = pair_at(level, dimension, neighbour).filter(|other| other.partner == position)?;
        (kind_at(level, blocks, dimension, neighbour) == Some(kind)).then_some(ChestPair {
            lead: !other.lead,
            partner: neighbour,
        })
    })
}

fn valid_partner(level: &Level, blocks: &BlockRegistry, dimension: i32, kind: ContainerKind, position: IVec3, own: ChestPair) -> bool {
    adjacent(own.partner, position)
        && kind_at(level, blocks, dimension, own.partner) == Some(kind)
        && pair_at(level, dimension, own.partner).is_some_and(|other| other.partner == position && other.lead != own.lead)
}

pub fn resolve_container(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> Option<ResolvedContainer> {
    let kind = kind_at(level, blocks, dimension, position)?;
    let single = ResolvedContainer { kind, lead: position, follower: None };
    if !kind.pairs() {
        return Some(single);
    }
    let Some(own) = pair_at(level, dimension, position) else { return Some(single) };
    if !valid_partner(level, blocks, dimension, kind, position, own) {
        return Some(single);
    }
    Some(if own.lead {
        ResolvedContainer {
            kind,
            lead: position,
            follower: Some(own.partner),
        }
    } else {
        ResolvedContainer {
            kind,
            lead: own.partner,
            follower: Some(position),
        }
    })
}

fn load_container(level: &Level, items: &ItemRegistry, dimension: i32, resolved: &ResolvedContainer) -> Inventory {
    let size = resolved.size();
    level
        .dimension(dimension)
        .and_then(|dimension| dimension.get_block_entity(resolved.lead.x, resolved.lead.y, resolved.lead.z))
        .map_or_else(|| Inventory::new(size), |nbt| container_from_nbt(nbt, size, items, level))
}

pub fn merge_into_double(lead: &Inventory) -> Inventory {
    let mut double = Inventory::new(DOUBLE_CHEST_SIZE);
    for (slot, stack) in lead.slots().iter().take(CHEST_SIZE).enumerate() {
        double.set(slot, stack.clone());
    }
    double
}

pub fn split_double(double: &Inventory, broken_is_lead: bool) -> (Vec<ItemStack>, Inventory) {
    let (broken_range, kept_range) = if broken_is_lead {
        (0..CHEST_SIZE, CHEST_SIZE..DOUBLE_CHEST_SIZE)
    } else {
        (CHEST_SIZE..DOUBLE_CHEST_SIZE, 0..CHEST_SIZE)
    };
    let slots = double.slots();
    let dropped = slots[broken_range].iter().filter(|stack| !stack.is_empty()).cloned().collect();
    let mut survivor = Inventory::new(CHEST_SIZE);
    for (slot, stack) in slots[kept_range].iter().enumerate() {
        survivor.set(slot, stack.clone());
    }
    (dropped, survivor)
}

pub fn chest_facing(yaw: f32) -> &'static str {
    CARDINALS[(direction_from_yaw(yaw) + 2).rem_euclid(4) as usize]
}

pub fn barrel_facing(pitch: f32, yaw: f32) -> i32 {
    if pitch > STEEP_PITCH {
        return 1;
    }
    if pitch < -STEEP_PITCH {
        return 0;
    }
    match chest_facing(yaw) {
        "north" => 2,
        "south" => 3,
        "west" => 4,
        _ => 5,
    }
}

pub fn pair_sides(facing: &str) -> [IVec3; 2] {
    match facing {
        "north" | "south" => [IVec3::X, IVec3::NEG_X],
        _ => [IVec3::Z, IVec3::NEG_Z],
    }
}

fn facing_of(blocks: &BlockRegistry, block: i32) -> Option<String> {
    match blocks.get_permutation(block)?.get_state_value(CARDINAL_DIRECTION)? {
        BlockState::Enum(value) => Some(value.as_ref().to_string()),
        _ => None,
    }
}

fn oriented_block(blocks: &BlockRegistry, block: i32, kind: ContainerKind, pitch: f32, yaw: f32) -> Option<i32> {
    let identifier = blocks.get_permutation(block)?.get_identifier().to_owned();
    match kind.component.placement {
        InventoryPlacement::Unchanged => None,
        InventoryPlacement::PitchFacing => blocks.get_block_id_with_states(&identifier, &[(FACING_DIRECTION, BlockState::Int(barrel_facing(pitch, yaw))), (OPEN_BIT, BlockState::Bool(false))]),
        InventoryPlacement::Cardinal => blocks.get_block_id_with_states(&identifier, &[(CARDINAL_DIRECTION, BlockState::Enum(chest_facing(yaw).into()))]),
    }
}

fn set_barrel_open(level: &mut Level, blocks: &BlockRegistry, dimension: i32, position: IVec3, open: bool, writer: &mut MessageWriter<BlockUpdatedMessage>) {
    let Some(block) = level.get_block(dimension, position.x, position.y, position.z, 0) else { return };
    let Some(permutation) = blocks.get_permutation(block) else { return };
    if !ContainerKind::of(blocks, block).is_some_and(ContainerKind::opens_by_state) {
        return;
    }
    let identifier = permutation.get_identifier().to_owned();
    let Some(BlockState::Int(facing)) = permutation.get_state_value(FACING_DIRECTION) else { return };
    let Some(target) = blocks.get_block_id_with_states(&identifier, &[(FACING_DIRECTION, BlockState::Int(*facing)), (OPEN_BIT, BlockState::Bool(open))]) else {
        return;
    };
    if target != block {
        level.set_block_keeping_entity(dimension, position.x, position.y, position.z, 0, target, writer);
    }
}

pub fn open_container_packets(session: &mut Session, actor: &ActorId, open: &OpenContainer, inventory: &Inventory) {
    session.send(BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id: open.window,
            container_type: open.kind.window_type(),
            position: NetworkBlockPosition {
                x: open.position.x,
                y: open.position.y,
                z: open.position.z,
            },
            target_actor_id: ActorUniqueID(actor.unique_id),
        }
        .into(),
    ));
    send_inventory(session, inventory, open.window, ContainerEnumName::LevelEntityContainer);
}

fn send_close(session: &mut Session, window: ContainerID) {
    session.send(BedrockProtocol::ContainerClosePacket(
        ContainerClosePacket {
            container_id: window,
            container_type: ContainerType::Container,
            server_initiated_close: true,
        }
        .into(),
    ));
}

fn lid_events(resolved: &ResolvedContainer, dimension: i32, value: i32, lids: &mut MessageWriter<BlockEventMessage>) {
    if !resolved.kind.has_lid() {
        return;
    }
    for position in resolved.positions() {
        lids.write(BlockEventMessage {
            dimension_id: dimension,
            position,
            event_type: LID_EVENT,
            value,
        });
    }
}

type Opening = (
    Entity,
    &'static mut Session,
    &'static Transform,
    &'static ChunkView,
    &'static ActorId,
    Has<Dead>,
    Option<&'static OpenContainer>,
    Option<&'static EnderChest>,
);

#[derive(SystemParam)]
pub struct OpenContainersParams<'w, 's> {
    requests: MessageReader<'w, 's, OpenContainerRequest>,
    level: ResMut<'w, Level>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    store: ResMut<'w, ContainerStore>,
    players: Query<'w, 's, Opening>,
    commands: Commands<'w, 's>,
    lids: MessageWriter<'w, BlockEventMessage>,
    closed: MessageWriter<'w, ContainerClosedMessage>,
    inventory_writer: MessageWriter<'w, InventoryMessage>,
    block_writer: MessageWriter<'w, BlockUpdatedMessage>,
}

pub fn open_containers(params: OpenContainersParams) {
    let OpenContainersParams {
        mut requests,
        mut level,
        blocks,
        items,
        mut store,
        mut players,
        mut commands,
        mut lids,
        mut closed,
        mut inventory_writer,
        mut block_writer,
    } = params;
    for request in requests.read() {
        let Ok((entity, mut session, transform, view, actor, dead, current, ender)) = players.get_mut(request.entity) else {
            continue;
        };
        let (dimension, position) = (request.dimension, request.position);
        if dead || session.get_state() != SessionState::Play || view.dimension != dimension || !within_reach(transform, position) {
            continue;
        }
        let Some(resolved) = resolve_container(&level, &blocks, dimension, position) else {
            continue;
        };

        let (key, shown_at) = if resolved.kind.is_personal() {
            (ContainerKey::Ender(entity), position)
        } else {
            (ContainerKey::Block(dimension, resolved.lead), resolved.lead)
        };
        let open = OpenContainer {
            window: CONTAINER_WINDOW,
            dimension,
            position: shown_at,
            key,
            kind: resolved.kind,
        };
        if let Some(current) = current {
            if *current == open {
                continue;
            }
            send_close(&mut session, current.window);
            closed.write(ContainerClosedMessage {
                entity,
                dimension: current.dimension,
                position: current.position,
            });
            inventory_writer.write(InventoryMessage::Closed {
                entity,
                container_id: current.window.0 as u32,
            });
        }

        if store.chests.get(&key).is_some_and(|held| held.size() != resolved.size()) {
            store.chests.remove(&key);
        }
        let inventory = store.chests.entry(key).or_insert_with(|| match ender {
            Some(chest) if resolved.kind.is_personal() => chest.0.clone(),
            _ if resolved.kind.is_personal() => EnderChest::new().0,
            _ => load_container(&level, &items, dimension, &resolved),
        });
        open_container_packets(&mut session, actor, &open, inventory);
        commands.entity(entity).insert(open);
        lid_events(&resolved, dimension, 1, &mut lids);
        if resolved.kind.opens_by_state() {
            set_barrel_open(&mut level, &blocks, dimension, position, true, &mut block_writer);
        }
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type Viewing = (Entity, &'static mut Session, &'static Transform, &'static ChunkView, &'static OpenContainer, Has<Dead>);

pub fn close_unreachable_containers(
    mut players: Query<Viewing>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    store: Res<ContainerStore>,
    mut commands: Commands,
    mut closed: MessageWriter<ContainerClosedMessage>,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for (entity, mut session, transform, view, open, dead) in &mut players {
        let intact = resolve_container(&level, &blocks, open.dimension, open.position)
            .is_some_and(|resolved| (resolved.kind.is_personal() || resolved.lead == open.position) && store.get(&open.key).is_some_and(|held| held.size() == resolved.size()));
        let reachable = !dead && view.dimension == open.dimension && within_reach(transform, open.position) && intact;
        if reachable {
            continue;
        }

        send_close(&mut session, open.window);
        commands.entity(entity).remove::<OpenContainer>();
        closed.write(ContainerClosedMessage {
            entity,
            dimension: open.dimension,
            position: open.position,
        });
        inventory_writer.write(InventoryMessage::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub fn close_leaving_containers(mut quits: MessageReader<PlayerConnectionMessage>, viewers: Query<&OpenContainer>, mut closed: MessageWriter<ContainerClosedMessage>) {
    for message in quits.read() {
        let PlayerConnectionMessage::Quit { entity, .. } = message else { continue };
        let Ok(open) = viewers.get(*entity) else { continue };
        closed.write(ContainerClosedMessage {
            entity: *entity,
            dimension: open.dimension,
            position: open.position,
        });
    }
}

pub fn settle_closed_containers(
    mut reader: MessageReader<ContainerClosedMessage>,
    viewers: Query<(Entity, &OpenContainer)>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    mut lids: MessageWriter<BlockEventMessage>,
    mut block_writer: MessageWriter<BlockUpdatedMessage>,
) {
    let closing: Vec<ContainerClosedMessage> = reader.read().copied().collect();
    for message in &closing {
        let watched = viewers
            .iter()
            .any(|(entity, open)| open.at(message.dimension, message.position) && !closing.iter().any(|closed| closed.entity == entity));
        if watched {
            continue;
        }
        let Some(resolved) = resolve_container(&level, &blocks, message.dimension, message.position) else {
            continue;
        };
        lid_events(&resolved, message.dimension, 0, &mut lids);
        if resolved.kind.opens_by_state() {
            set_barrel_open(&mut level, &blocks, message.dimension, message.position, false, &mut block_writer);
        }
    }
}

#[derive(SystemParam)]
pub struct DropBrokenContainersParams<'w, 's> {
    reader: MessageReader<'w, 's, BlockBreakMessage>,
    views: Query<'w, 's, &'static ChunkView>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    store: ResMut<'w, ContainerStore>,
    level: ResMut<'w, Level>,
    server_state: ResMut<'w, ServerState>,
    commands: Commands<'w, 's>,
    changed: MessageWriter<'w, BlockEntityChangedMessage>,
}

pub fn drop_broken_containers(params: DropBrokenContainersParams) {
    let DropBrokenContainersParams {
        mut reader,
        views,
        blocks,
        items,
        mut store,
        mut level,
        mut server_state,
        mut commands,
        mut changed,
    } = params;
    for message in reader.read() {
        let Some(kind) = container_kind(&blocks, message.block_id) else { continue };
        if kind.is_personal() {
            continue;
        }
        let Ok(view) = views.get(message.entity) else { continue };
        let (dimension, position) = (view.dimension, message.position);

        let pair = broken_pair(&level, &blocks, dimension, kind, position);
        let dropped: Vec<ItemStack> = match pair {
            Some(pair) => {
                let lead = if pair.lead { position } else { pair.partner };
                let key = ContainerKey::Block(dimension, lead);
                let resolved = ResolvedContainer {
                    kind,
                    lead,
                    follower: Some(if pair.lead { pair.partner } else { position }),
                };
                let double = store.chests.remove(&key).unwrap_or_else(|| load_container(&level, &items, dimension, &resolved));
                store.changed.retain(|(changed, _)| *changed != key);
                let (dropped, survivor) = split_double(&double, pair.lead);
                if let Some(target) = level.dimension_mut(dimension) {
                    target.remove_block_entity(position.x, position.y, position.z);
                    target.set_block_entity(pair.partner.x, pair.partner.y, pair.partner.z, container_to_nbt(kind, pair.partner, None, &survivor, &items, &blocks));
                }
                changed.write(BlockEntityChangedMessage {
                    dimension_id: dimension,
                    position: pair.partner,
                });
                dropped
            }
            None => {
                let key = ContainerKey::Block(dimension, position);
                let resolved = ResolvedContainer { kind, lead: position, follower: None };
                let inventory = store.chests.remove(&key).unwrap_or_else(|| load_container(&level, &items, dimension, &resolved));
                store.changed.retain(|(changed, _)| *changed != key);
                if let Some(target) = level.dimension_mut(dimension) {
                    target.remove_block_entity(position.x, position.y, position.z);
                }
                inventory.slots().iter().filter(|stack| !stack.is_empty()).cloned().collect()
            }
        };

        for stack in dropped {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), position.as_vec3() + Vec3::splat(0.5), dimension);
        }
    }
}

pub fn persist_containers(
    mut store: ResMut<ContainerStore>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    viewers: Query<(Entity, &OpenContainer)>,
    mut sessions: Query<&mut Session>,
    mut enders: Query<&mut EnderChest>,
) {
    let changes = std::mem::take(&mut store.changed);
    for (index, &(key, by)) in changes.iter().enumerate() {
        if changes[..index].iter().any(|&(earlier, earlier_by)| earlier == key && earlier_by == by) {
            continue;
        }
        let Some(inventory) = store.chests.get(&key) else { continue };

        match key {
            ContainerKey::Block(dimension, position) => {
                let Some(resolved) = resolve_container(&level, &blocks, dimension, position).filter(|resolved| resolved.lead == position) else {
                    continue;
                };
                let pair = resolved.follower.map(|partner| ChestPair { lead: true, partner });
                if let Some(target) = level.dimension_mut(dimension) {
                    target.set_block_entity(position.x, position.y, position.z, container_to_nbt(resolved.kind, position, pair, inventory, &items, &blocks));
                }
            }
            ContainerKey::Ender(owner) => {
                if let Ok(mut chest) = enders.get_mut(owner) {
                    chest.0 = inventory.clone();
                }
            }
        }

        for (viewer, open) in &viewers {
            if open.key() != key || viewer == by {
                continue;
            }
            if let Ok(mut session) = sessions.get_mut(viewer) {
                send_inventory(&mut session, inventory, open.window, ContainerEnumName::LevelEntityContainer);
            }
        }
    }

    store.chests.retain(|key, _| viewers.iter().any(|(_, open)| open.key() == *key));
}

pub fn broadcast_block_events(mut reader: MessageReader<BlockEventMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }

            session.send(BedrockProtocol::BlockEventPacket(
                BlockEventPacket {
                    block_position: NetworkBlockPosition {
                        x: message.position.x,
                        y: message.position.y,
                        z: message.position.z,
                    },
                    event_type: message.event_type,
                    event_value: message.value,
                }
                .into(),
            ));
        }
    }
}

pub fn broadcast_block_entities(mut reader: MessageReader<BlockEntityChangedMessage>, level: Res<Level>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        let position = message.position;
        let Some(nbtx::Value::Compound(tag)) = level
            .dimension(message.dimension_id)
            .and_then(|dimension| dimension.get_block_entity(position.x, position.y, position.z))
        else {
            continue;
        };
        let actor_data_tags: HashMap<String, nbtx::Value> = tag
            .iter()
            .filter(|(key, _)| key.as_slice() != "Items".as_bytes())
            .map(|(key, value)| (String::from_utf8_lossy(key).into_owned(), value.clone()))
            .collect();

        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }
            session.send(BedrockProtocol::BlockActorDataPacket(
                BlockActorDataPacket {
                    block_position: NetworkBlockPosition {
                        x: position.x,
                        y: position.y,
                        z: position.z,
                    },
                    actor_data_tags: actor_data_tags.clone(),
                }
                .into(),
            ));
        }
    }
}

fn try_pair(level: &mut Level, blocks: &BlockRegistry, dimension: i32, kind: ContainerKind, position: IVec3, facing: &str, changed: &mut MessageWriter<BlockEntityChangedMessage>) {
    let neighbour = pair_sides(facing).into_iter().map(|side| position + side).find(|&candidate| {
        let same_facing = level
            .get_block(dimension, candidate.x, candidate.y, candidate.z, 0)
            .is_some_and(|block| container_kind(blocks, block) == Some(kind) && facing_of(blocks, block).as_deref() == Some(facing));
        same_facing && pair_at(level, dimension, candidate).is_none()
    });
    let Some(neighbour) = neighbour else { return };
    let Some(target) = level.dimension_mut(dimension) else { return };

    let mut lead_tag = match target.get_block_entity(neighbour.x, neighbour.y, neighbour.z) {
        Some(nbtx::Value::Compound(tag)) => tag.clone(),
        _ => {
            let mut tag = container_tag(kind, neighbour);
            tag.insert("Items".into(), slots_to_nbt(&[]));
            tag
        }
    };
    insert_pair(&mut lead_tag, ChestPair { lead: true, partner: position });
    let mut follower_tag = container_tag(kind, position);
    follower_tag.insert("Items".into(), slots_to_nbt(&[]));
    insert_pair(&mut follower_tag, ChestPair { lead: false, partner: neighbour });
    target.set_block_entity(neighbour.x, neighbour.y, neighbour.z, nbtx::Value::Compound(lead_tag));
    target.set_block_entity(position.x, position.y, position.z, nbtx::Value::Compound(follower_tag));

    for position in [neighbour, position] {
        changed.write(BlockEntityChangedMessage { dimension_id: dimension, position });
    }
}

pub fn complete_container_placement(
    mut reader: MessageReader<BlockPlaceMessage>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    mut block_writer: MessageWriter<BlockUpdatedMessage>,
    mut changed: MessageWriter<BlockEntityChangedMessage>,
) {
    for message in reader.read() {
        let Some(kind) = container_kind(&blocks, message.block_id) else { continue };
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let (dimension, position) = (dimension.0, message.position);
        let (pitch, yaw) = (transform.rotation.x, transform.rotation.y);

        if let Some(oriented) = oriented_block(&blocks, message.block_id, kind, pitch, yaw)
            && level.get_block(dimension, position.x, position.y, position.z, 0) == Some(message.block_id)
        {
            level.set_block_keeping_entity(dimension, position.x, position.y, position.z, 0, oriented, &mut block_writer);
        }
        if kind.pairs() {
            try_pair(&mut level, &blocks, dimension, kind, position, chest_facing(yaw), &mut changed);
        }
    }
}

pub struct ContainerPlugin;

impl Plugin for ContainerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ContainerStore>()
            .add_message::<OpenContainerRequest>()
            .add_message::<ContainerClosedMessage>()
            .add_message::<BlockEventMessage>()
            .add_message::<BlockEntityChangedMessage>()
            .add_systems(
                Tick,
                (
                    complete_container_placement.in_set(GameSet::World).after(crate::world::block::handle_block_actions),
                    (
                        persist_containers,
                        drop_broken_containers,
                        close_leaving_containers,
                        close_unreachable_containers,
                        open_containers,
                        settle_closed_containers,
                    )
                        .chain()
                        .in_set(GameSet::Actors),
                    (broadcast_block_events, broadcast_block_entities).in_set(GameSet::Broadcast),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_stack::ItemStack;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    fn chest(blocks: &BlockRegistry) -> ContainerKind {
        ContainerKind::of(blocks, blocks.get_block_id("minecraft:chest").unwrap()).unwrap()
    }

    fn registries() -> (ItemRegistry, BlockRegistry) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        (world.remove_resource::<ItemRegistry>().expect("item registry inserted"), blocks)
    }

    fn stack(items: &ItemRegistry, name: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(name).expect("item exists"),
            count,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        }
    }

    #[test]
    fn chest_nbt_roundtrips_items_and_position() {
        let (items, blocks) = registries();
        let stone = items.get("minecraft:stone").expect("stone exists");
        let stone_block = blocks.get_block_id("minecraft:stone").unwrap();

        let mut inventory = Inventory::new(CHEST_SIZE);
        inventory.set(0, stack(&items, "minecraft:apple", 12));
        inventory.set(
            26,
            ItemStack {
                id: stone,
                count: 64,
                meta: 0,
                block_runtime_id: stone_block,
                data: Some(Box::new(crate::item::item_data::ItemData {
                    damage: 4,
                    lore: vec!["line".to_string()],
                    ..Default::default()
                })),
            },
        );

        let nbt = container_to_nbt(chest(&blocks), IVec3::new(3, 70, -5), None, &inventory, &items, &blocks);
        let nbtx::Value::Compound(tag) = &nbt else { panic!("chest nbt is a compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Chest".into())));
        assert_eq!(tag.get("x".as_bytes()), Some(&nbtx::Value::Int(3)));
        assert_eq!(tag.get("y".as_bytes()), Some(&nbtx::Value::Int(70)));
        assert_eq!(tag.get("z".as_bytes()), Some(&nbtx::Value::Int(-5)));
        assert!(tag.get("pairx".as_bytes()).is_none());

        let restored = chest_from_nbt(&nbt, &items, &Level::in_memory("test", 0));
        assert_eq!(restored.size(), CHEST_SIZE);
        assert_eq!(restored.slots(), inventory.slots());
    }

    #[test]
    fn chest_nbt_survives_the_wire_format() {
        let (items, blocks) = registries();
        let mut inventory = Inventory::new(CHEST_SIZE);
        inventory.set(5, stack(&items, "minecraft:apple", 3));

        let nbt = container_to_nbt(chest(&blocks), IVec3::new(1, 2, 3), None, &inventory, &items, &blocks);
        let bytes = nbtx::to_le_bytes(&nbt).expect("serializes");
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).expect("deserializes");

        assert_eq!(chest_from_nbt(&decoded, &items, &Level::in_memory("test", 0)).slots(), inventory.slots());
    }

    #[test]
    fn items_in_missing_slots_or_unknown_items_are_skipped() {
        let (items, _) = registries();
        let mut tag = nbtx::Compound::new();
        let mut entry = nbtx::Compound::new();
        entry.insert("Slot".into(), nbtx::Value::Byte(90));
        entry.insert("Name".into(), nbtx::Value::String("minecraft:apple".into()));
        entry.insert("Count".into(), nbtx::Value::Byte(1));
        tag.insert("Items".into(), nbtx::Value::List(nbtx::ValueList::Compound(vec![entry])));

        let restored = chest_from_nbt(&nbtx::Value::Compound(tag), &items, &Level::in_memory("test", 0));

        assert!(restored.slots().iter().all(ItemStack::is_empty));
    }

    fn kind_named(blocks: &BlockRegistry, name: &str) -> Option<ContainerKind> {
        container_kind(blocks, blocks.get_block_id(name).unwrap())
    }

    #[test]
    fn every_container_block_is_recognised() {
        let (_, blocks) = registries();
        for name in ["minecraft:stone", "minecraft:furnace"] {
            assert_eq!(kind_named(&blocks, name), None, "{name}");
        }
        for name in ["minecraft:chest", "minecraft:trapped_chest", "minecraft:barrel", "minecraft:ender_chest"] {
            assert!(kind_named(&blocks, name).is_some(), "{name}");
        }
        assert!(kind_named(&blocks, "minecraft:ender_chest").unwrap().is_personal());
        assert!(kind_named(&blocks, "minecraft:chest").unwrap().pairs());
        assert!(kind_named(&blocks, "minecraft:trapped_chest").unwrap().pairs());
        assert!(kind_named(&blocks, "minecraft:barrel").unwrap().opens_by_state());
    }

    #[test]
    fn block_entity_ids_follow_vanilla() {
        let (_, blocks) = registries();
        let id = |name: &str| kind_named(&blocks, name).unwrap().block_entity_id();
        assert_eq!(id("minecraft:chest"), "Chest");
        assert_eq!(id("minecraft:trapped_chest"), "Chest");
        assert_eq!(id("minecraft:barrel"), "Barrel");
        assert_eq!(id("minecraft:ender_chest"), "EnderChest");
    }

    #[test]
    fn pair_data_roundtrips_and_followers_store_no_items() {
        let (items, blocks) = registries();
        let mut inventory = Inventory::new(DOUBLE_CHEST_SIZE);
        inventory.set(40, stack(&items, "minecraft:apple", 2));
        let lead_at = IVec3::new(0, 64, 0);
        let follower_at = IVec3::new(1, 64, 0);

        let lead = container_to_nbt(chest(&blocks), lead_at, Some(ChestPair { lead: true, partner: follower_at }), &inventory, &items, &blocks);
        let follower = container_to_nbt(chest(&blocks), follower_at, Some(ChestPair { lead: false, partner: lead_at }), &inventory, &items, &blocks);

        assert_eq!(chest_pair(&lead), Some(ChestPair { lead: true, partner: follower_at }));
        assert_eq!(chest_pair(&follower), Some(ChestPair { lead: false, partner: lead_at }));
        let nbtx::Value::Compound(tag) = &lead else { panic!("compound") };
        assert_eq!(tag.get("pairlead".as_bytes()), Some(&nbtx::Value::Byte(1)));
        assert_eq!(tag.get("pairx".as_bytes()), Some(&nbtx::Value::Int(1)));
        assert_eq!(tag.get("pairz".as_bytes()), Some(&nbtx::Value::Int(0)));
        let level = Level::in_memory("test", 0);
        assert_eq!(container_from_nbt(&lead, DOUBLE_CHEST_SIZE, &items, &level).slots(), inventory.slots());
        assert!(container_from_nbt(&follower, DOUBLE_CHEST_SIZE, &items, &level).slots().iter().all(ItemStack::is_empty));
    }

    #[test]
    fn merging_and_splitting_keep_each_half_with_its_owner() {
        let (items, _) = registries();
        let mut lead = Inventory::new(CHEST_SIZE);
        lead.set(3, stack(&items, "minecraft:apple", 4));
        let mut double = merge_into_double(&lead);
        double.set(30, stack(&items, "minecraft:stone", 9));

        let (dropped, survivor) = split_double(&double, true);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].count, 4);
        assert_eq!(survivor.size(), CHEST_SIZE);
        assert_eq!(survivor.get(3).unwrap().count, 9);

        let (dropped, survivor) = split_double(&double, false);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].count, 9);
        assert_eq!(survivor.get(3).unwrap().count, 4);
    }

    #[test]
    fn chests_face_the_player_and_pair_across_their_front() {
        assert_eq!(chest_facing(0.0), "north");
        assert_eq!(chest_facing(90.0), "east");
        assert_eq!(chest_facing(180.0), "south");
        assert_eq!(chest_facing(270.0), "west");
        assert_eq!(pair_sides("north"), [IVec3::X, IVec3::NEG_X]);
        assert_eq!(pair_sides("south"), [IVec3::X, IVec3::NEG_X]);
        assert_eq!(pair_sides("east"), [IVec3::Z, IVec3::NEG_Z]);
        assert_eq!(pair_sides("west"), [IVec3::Z, IVec3::NEG_Z]);
    }

    #[test]
    fn barrels_open_towards_the_player_or_straight_up_and_down() {
        assert_eq!(barrel_facing(0.0, 0.0), 2);
        assert_eq!(barrel_facing(0.0, 180.0), 3);
        assert_eq!(barrel_facing(10.0, 90.0), 5);
        assert_eq!(barrel_facing(0.0, 270.0), 4);
        assert_eq!(barrel_facing(80.0, 0.0), 1);
        assert_eq!(barrel_facing(-80.0, 0.0), 0);
    }

    #[test]
    fn oriented_blocks_exist_for_every_facing() {
        let (_, blocks) = registries();
        for name in ["minecraft:chest", "minecraft:trapped_chest", "minecraft:ender_chest"] {
            let block = blocks.get_block_id(name).unwrap();
            let kind = container_kind(&blocks, block).unwrap();
            for yaw in [0.0, 90.0, 180.0, 270.0] {
                let id = oriented_block(&blocks, block, kind, 0.0, yaw).expect("oriented block");
                assert_eq!(container_kind(&blocks, id).map(ContainerKind::block_entity_id), Some(kind.block_entity_id()));
                assert_eq!(facing_of(&blocks, id).as_deref(), Some(chest_facing(yaw)));
            }
        }
        let block = blocks.get_block_id("minecraft:barrel").unwrap();
        let barrel = oriented_block(&blocks, block, container_kind(&blocks, block).unwrap(), 80.0, 0.0).expect("barrel");
        assert!(container_kind(&blocks, barrel).is_some_and(ContainerKind::opens_by_state));
    }

    #[test]
    fn adjacency_is_horizontal_and_single_step() {
        let origin = IVec3::new(0, 64, 0);
        assert!(adjacent(origin, IVec3::new(1, 64, 0)));
        assert!(adjacent(origin, IVec3::new(0, 64, -1)));
        assert!(!adjacent(origin, IVec3::new(1, 64, 1)));
        assert!(!adjacent(origin, IVec3::new(0, 65, 0)));
        assert!(!adjacent(origin, IVec3::new(2, 64, 0)));
    }
}
