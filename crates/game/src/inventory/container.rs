use crate::actor::item::spawn_item;
use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use crate::block::component::placement_component::{PlacementComponent, PlacementOrientation};
use crate::block::component::window_component::{OpeningFeedback, WindowComponent};
use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockBroken, BlockEditStage, BlockPlaced};
use crate::entity::components::transform::Transform;
use crate::inventory::block_window::{self, BlockWindow, PairedWith};
use crate::inventory::net::inventory_content_packet;
use crate::inventory::window::{WindowBehavior, WindowBehaviors, WindowEffect, WindowOf};
use crate::inventory::{EnderChest, Inventory};
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::level::{BlockUpdated, DimensionId};
use crate::level::{DimensionAccess, DimensionAccessMut, DimensionsMut, levels};
use crate::player::persistence::{restore_slots, stored_slots};
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::{BlockStage, Blocks, Players};
use crate::server::ServerState;
use crate::world::bed::direction_from_yaw;
use crate::world::block_entity::{
    Activation, ActiveBlockEntities, BlockEntityBehavior, BlockEntityBehaviors, BlockEntityContext, BlockEntityKey, BlockEntityOutcome, BlockEntityState, BlockEntitySystems,
};
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, IntoScheduleConfigs, Query, Res, ResMut, World};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::any::Any;
use std::sync::Arc;

pub const CHEST_SIZE: usize = CHEST_SLOTS as usize;
pub const DOUBLE_CHEST_SIZE: usize = CHEST_SIZE * 2;

const CHEST_ENTITY_IDS: [&str; 5] = ["Chest", "Barrel", "Hopper", "Dropper", "Dispenser"];
const LID_EVENT: i32 = 1;
const CARDINAL_DIRECTION: &str = "minecraft:cardinal_direction";
const FACING_DIRECTION: &str = "facing_direction";
const OPEN_BIT: &str = "open_bit";
const CARDINALS: [&str; 4] = ["south", "west", "north", "east"];
const STEEP_PITCH: f32 = 45.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerKind {
    block: BlockId,
    sharing: InventorySharing,
    placement: Option<PlacementOrientation>,
}

impl ContainerKind {
    pub fn of(blocks: &BlockRegistry, block: BlockId) -> Option<Self> {
        let inventory = blocks.component::<InventoryComponent>(block)?;
        if !inventory.access.is_empty() {
            return None;
        }
        let definition = blocks.get_block_id(blocks.get_permutation(block)?.get_identifier())?;
        Some(Self {
            block: definition,
            sharing: inventory.sharing,
            placement: blocks.component::<PlacementComponent>(block).map(|component| component.orientation),
        })
    }

    pub fn pairs(self) -> bool {
        self.sharing == InventorySharing::Paired
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockContainerChanged {
    pub dimension_id: DimensionId,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEntityChanged {
    pub dimension_id: DimensionId,
    pub position: IVec3,
}

fn kind_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<ContainerKind> {
    level.get_block(dimension, position.into(), 0).and_then(|block| ContainerKind::of(blocks, block))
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

fn insert_pair(tag: &mut nbtx::Compound, pair: ChestPair) {
    tag.insert("pairlead".into(), nbtx::Value::Byte(pair.lead as i8));
    tag.insert("pairx".into(), nbtx::Value::Int(pair.partner.x));
    tag.insert("pairz".into(), nbtx::Value::Int(pair.partner.z));
}

fn fresh_tag(blocks: &BlockRegistry, block: BlockId, position: IVec3) -> Option<nbtx::Compound> {
    let mut tag = blocks.component::<BlockEntityComponent>(block)?.base_tag(position.x, position.y, position.z);
    tag.insert("Findable".into(), nbtx::Value::Byte(0));
    tag.insert("Items".into(), slots_to_nbt(&[]));
    Some(tag)
}

pub fn container_to_nbt(mut tag: nbtx::Compound, pair: Option<ChestPair>, inventory: &Inventory, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    tag.insert("Findable".into(), nbtx::Value::Byte(0));
    tag.insert("Items".into(), slots_to_nbt(&stored_slots(inventory, items, blocks)));
    if let Some(pair) = pair {
        insert_pair(&mut tag, pair);
    }
    nbtx::Value::Compound(tag)
}

pub fn container_from_nbt(nbt: &nbtx::Value, size: usize, items: &ItemRegistry, resolve: &dyn Fn(&nbtx::Compound) -> Option<i32>) -> Inventory {
    let mut inventory = Inventory::new(size);
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut inventory, items, resolve);
    }
    inventory
}

fn adjacent(a: IVec3, b: IVec3) -> bool {
    a.y == b.y && (a.x - b.x).abs() + (a.z - b.z).abs() == 1
}

fn pair_at(level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3) -> Option<ChestPair> {
    level.get_block_entity(dimension, position.into()).and_then(chest_pair)
}

fn broken_pair(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, kind: ContainerKind, position: IVec3) -> Option<ChestPair> {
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

fn valid_partner(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, kind: ContainerKind, position: IVec3, own: ChestPair) -> bool {
    adjacent(own.partner, position)
        && kind_at(level, blocks, dimension, own.partner) == Some(kind)
        && pair_at(level, dimension, own.partner).is_some_and(|other| other.partner == position && other.lead != own.lead)
}

fn valid_pair(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, kind: ContainerKind, position: IVec3) -> Option<ChestPair> {
    if !kind.pairs() {
        return None;
    }
    pair_at(level, dimension, position).filter(|own| valid_partner(level, blocks, dimension, kind, position, *own))
}

type ResolvedKeys = (BlockEntityKey, Option<BlockEntityKey>);

fn resolve_keys(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<ResolvedKeys> {
    let kind = kind_at(level, blocks, dimension, position)?;
    let key = |position| BlockEntityKey::new(dimension, position);
    let Some(own) = valid_pair(level, blocks, dimension, kind, position) else {
        return Some((key(position), None));
    };
    Some(if own.lead {
        (key(position), Some(key(own.partner)))
    } else {
        (key(own.partner), Some(key(position)))
    })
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
        _ => [IVec3::NEG_Z, IVec3::Z],
    }
}

fn facing_of(blocks: &BlockRegistry, block: BlockId) -> Option<String> {
    match blocks.get_permutation(block)?.get_state_value(CARDINAL_DIRECTION)? {
        BlockState::Enum(value) => Some(value.as_ref().to_string()),
        _ => None,
    }
}

fn oriented_block(blocks: &BlockRegistry, block: BlockId, kind: ContainerKind, pitch: f32, yaw: f32) -> Option<BlockId> {
    let identifier = blocks.get_permutation(block)?.get_identifier().to_owned();
    match kind.placement {
        None => None,
        Some(PlacementOrientation::PitchFacing) => blocks.get_block_id_with_states(&identifier, &[(FACING_DIRECTION, BlockState::Int(barrel_facing(pitch, yaw))), (OPEN_BIT, BlockState::Bool(false))]),
        Some(PlacementOrientation::Cardinal) => blocks.get_block_id_with_states(&identifier, &[(CARDINAL_DIRECTION, BlockState::Enum(chest_facing(yaw).into()))]),
    }
}

fn barrel_effect(level: &dyn DimensionAccess, blocks: &BlockRegistry, at: BlockEntityKey, open: bool) -> Option<WindowEffect> {
    let block = level.get_block(at.dimension, at.position.into(), 0)?;
    let permutation = blocks.get_permutation(block)?;
    let identifier = permutation.get_identifier().to_owned();
    let Some(BlockState::Int(facing)) = permutation.get_state_value(FACING_DIRECTION) else {
        return None;
    };
    let target = blocks.get_block_id_with_states(&identifier, &[(FACING_DIRECTION, BlockState::Int(*facing)), (OPEN_BIT, BlockState::Bool(open))])?;
    (target != block).then_some(WindowEffect::ReplaceBlock { at, block: target })
}

pub struct ChestState {
    pub slots: Inventory,
    pub loot_table: Option<String>,
    pub loot_seed: i32,
}

impl BlockEntityState for ChestState {
    fn tick(&mut self, _ctx: &BlockEntityContext) -> BlockEntityOutcome {
        BlockEntityOutcome::default()
    }

    fn is_active(&self) -> bool {
        false
    }

    fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value {
        let base = ctx
            .blocks
            .component::<BlockEntityComponent>(ctx.block_id)
            .map_or_else(nbtx::Compound::new, |component| component.base_tag(ctx.position.x, ctx.position.y, ctx.position.z));
        let pair = ContainerKind::of(ctx.blocks, ctx.block_id).and_then(|kind| valid_pair(ctx.level, ctx.blocks, ctx.dimension, kind, ctx.position));
        let mut value = container_to_nbt(base, pair, &self.slots, ctx.items, ctx.blocks);
        if let (Some(table), nbtx::Value::Compound(tag)) = (&self.loot_table, &mut value) {
            tag.insert("LootTable".into(), nbtx::Value::String(table.as_str().into()));
            tag.insert("LootTableSeed".into(), nbtx::Value::Int(self.loot_seed));
        }
        value
    }

    fn drops(&self) -> Vec<ItemStack> {
        self.slots.slots().iter().filter(|stack| !stack.is_empty()).cloned().collect()
    }

    fn inventory(&self) -> Option<&Inventory> {
        Some(&self.slots)
    }

    fn inventory_mut(&mut self) -> Option<&mut Inventory> {
        Some(&mut self.slots)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn string_of(tag: &nbtx::Compound, key: &str) -> Option<String> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::String(value)) if !value.is_empty() => Some(value.to_string()),
        _ => None,
    }
}

fn int_of(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

pub struct ChestBehavior;

impl BlockEntityBehavior for ChestBehavior {
    fn activation(&self) -> Activation {
        Activation::WhileActive
    }

    fn create(&self, nbt: Option<&nbtx::Value>, ctx: &BlockEntityContext) -> Box<dyn BlockEntityState> {
        let size = ctx.blocks.component::<InventoryComponent>(ctx.block_id).map_or(CHEST_SIZE, |component| component.slots as usize);
        let (slots, loot_table, loot_seed) = match nbt {
            Some(value @ nbtx::Value::Compound(tag)) => (
                container_from_nbt(value, size, ctx.items, &|tag| ctx.level.resolve_block_tag(ctx.dimension, tag)),
                string_of(tag, "LootTable"),
                int_of(tag, "LootTableSeed").unwrap_or(0),
            ),
            _ => (Inventory::new(size), None, 0),
        };
        Box::new(ChestState { slots, loot_table, loot_seed })
    }
}

fn resolve_world_keys(world: &World, dimension: DimensionId, position: IVec3) -> Option<ResolvedKeys> {
    resolve_keys(levels::dimension(world, dimension)?, world.resource::<BlockRegistry>(), dimension, position)
}

fn container_anchor(world: &World, window: Entity) -> Option<BlockEntityKey> {
    world.get::<BlockWindow>(window).map(|block| block.0)
}

fn open_container(world: &mut World, window: Entity) -> bool {
    let Some(clicked) = container_anchor(world, window) else {
        return false;
    };
    let Some((lead, follower)) = resolve_world_keys(world, clicked.dimension, clicked.position) else {
        return false;
    };
    let mut entity = world.entity_mut(window);
    entity.insert(BlockWindow(lead));
    if let Some(follower) = follower {
        entity.insert(PairedWith(follower));
    }
    block_window::open_stored(world, window)
}

fn container_is_valid(world: &World, window: Entity) -> bool {
    let Some(anchor) = container_anchor(world, window) else {
        return false;
    };
    let paired = world.get::<PairedWith>(window).map(|paired| paired.0);
    block_window::is_valid(world, window) && resolve_world_keys(world, anchor.dimension, anchor.position) == Some((anchor, paired))
}

fn container_feedback(world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
    let Some(anchor) = container_anchor(world, window) else {
        return Vec::new();
    };
    let blocks = world.resource::<BlockRegistry>();
    let Some(level) = levels::dimension(world, anchor.dimension) else {
        return Vec::new();
    };
    let Some((lead, follower)) = resolve_keys(level, blocks, anchor.dimension, anchor.position) else {
        return Vec::new();
    };
    let Some(block) = level.get_block(anchor.position.into(), 0) else {
        return Vec::new();
    };
    let Some(opening) = blocks.component::<WindowComponent>(block).and_then(|component| component.opening.clone()) else {
        return Vec::new();
    };
    let mut effects: Vec<WindowEffect> = match opening {
        OpeningFeedback::Lid(_) => std::iter::once(lead)
            .chain(follower)
            .map(|at| WindowEffect::BlockEvent {
                at,
                event: LID_EVENT,
                value: i32::from(open),
            })
            .collect(),
        OpeningFeedback::OpenBit(_) => barrel_effect(level, blocks, anchor, open).into_iter().collect(),
    };
    let sounds = opening.sounds();
    effects.push(WindowEffect::Sound {
        at: anchor,
        name: if open { sounds.open.clone() } else { sounds.close.clone() },
        data: block.raw(),
    });
    effects
}

pub struct ChestWindow;

impl WindowBehavior for ChestWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Container
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        matches!(container, ContainerEnumName::LevelEntityContainer).then_some(slot)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
        true
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        vec![inventory_content_packet(inventory, window, ContainerEnumName::LevelEntityContainer)]
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        open_container(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        container_is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::stored_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_stored(world, window, edited);
    }

    fn effects(&self, world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
        container_feedback(world, window, open)
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        block_window::co_viewers(world, window)
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

pub struct EnderChestWindow;

impl WindowBehavior for EnderChestWindow {
    fn container_type(&self) -> ContainerType {
        ChestWindow.container_type()
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        ChestWindow.slot_of(container, slot)
    }

    fn accepts(&self, items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        ChestWindow.accepts(items, recipes, slot, stack)
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        ChestWindow.slot_packets(window, inventory)
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        let owned = world.get::<WindowOf>(window).is_some_and(|viewer| world.get::<EnderChest>(viewer.0).is_some());
        owned && container_anchor(world, window).is_some_and(|anchor| resolve_world_keys(world, anchor.dimension, anchor.position).is_some())
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        container_is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        let owner = world.get::<WindowOf>(window)?.0;
        world.get::<EnderChest>(owner).map(|chest| chest.0.clone())
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        let Some(owner) = world.get::<WindowOf>(window).map(|viewer| viewer.0) else {
            return;
        };
        if let Some(mut chest) = world.get_mut::<EnderChest>(owner) {
            chest.0 = edited;
        }
    }

    fn effects(&self, world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
        container_feedback(world, window, open)
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        block_window::co_viewers(world, window)
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

pub struct ContainerWindow {
    container_type: ContainerType,
}

impl ContainerWindow {
    pub fn new(container_type: ContainerType) -> Self {
        Self { container_type }
    }
}

impl WindowBehavior for ContainerWindow {
    fn container_type(&self) -> ContainerType {
        self.container_type.clone()
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        ChestWindow.slot_of(container, slot)
    }

    fn accepts(&self, items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        ChestWindow.accepts(items, recipes, slot, stack)
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        ChestWindow.slot_packets(window, inventory)
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        open_container(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        container_is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::stored_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_stored(world, window, edited);
    }

    fn effects(&self, world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
        container_feedback(world, window, open)
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        block_window::co_viewers(world, window)
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

#[derive(SystemParam)]
pub struct UnpairBrokenChestsParams<'w, 's> {
    reader: MessageReader<'w, 's, BlockBroken>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    store: ResMut<'w, ActiveBlockEntities>,
    level: DimensionsMut<'w, 's>,
    server_state: ResMut<'w, ServerState>,
    commands: Commands<'w, 's>,
    changed: MessageWriter<'w, BlockEntityChanged>,
}

pub fn unpair_broken_chests(params: UnpairBrokenChestsParams) {
    let UnpairBrokenChestsParams {
        mut reader,
        blocks,
        items,
        mut store,
        mut level,
        mut server_state,
        mut commands,
        mut changed,
    } = params;
    for message in reader.read() {
        let Some(kind) = ContainerKind::of(&blocks, message.block_id).filter(|kind| kind.pairs()) else {
            continue;
        };
        let (dimension, position) = (message.dimension, message.position);
        let Some(pair) = broken_pair(&level, &blocks, dimension, kind, position) else { continue };

        let broken = BlockEntityKey::new(dimension, position);
        let dropped = match store.take(&broken) {
            Some(state) => state.drops(),
            None => level
                .get_block_entity(dimension, position.into())
                .map(|nbt| container_from_nbt(nbt, CHEST_SIZE, &items, &|tag| level.resolve_block_tag(dimension, tag)))
                .map(|inventory| inventory.slots().iter().filter(|stack| !stack.is_empty()).cloned().collect())
                .unwrap_or_default(),
        };
        level.remove_block_entity(dimension, position.into());

        let partner = pair.partner;
        if let Some(nbtx::Value::Compound(mut tag)) = level.get_block_entity(dimension, partner.into()).cloned() {
            tag.shift_remove("pairlead".as_bytes());
            tag.shift_remove("pairx".as_bytes());
            tag.shift_remove("pairz".as_bytes());
            level.set_block_entity(dimension, partner.into(), nbtx::Value::Compound(tag));
        }
        changed.write(BlockEntityChanged {
            dimension_id: dimension,
            position: partner,
        });

        for stack in dropped {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), position.as_vec3() + Vec3::splat(0.5), dimension);
        }
    }
}

#[cfg(test)]
fn try_pair(level: &mut dyn DimensionAccessMut, blocks: &BlockRegistry, dimension: DimensionId, kind: ContainerKind, placed_block: BlockId, position: IVec3, facing: &str) -> Option<IVec3> {
    let neighbour = pair_partner(level, blocks, dimension, kind, position, facing)?;
    pair_with(level, blocks, dimension, placed_block, position, neighbour)?;
    Some(neighbour)
}

fn pair_partner(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, kind: ContainerKind, position: IVec3, facing: &str) -> Option<IVec3> {
    pair_sides(facing).into_iter().map(|side| position + side).find(|&candidate| {
        let same_facing = level
            .get_block(dimension, candidate.into(), 0)
            .is_some_and(|block| ContainerKind::of(blocks, block) == Some(kind) && facing_of(blocks, block).as_deref() == Some(facing));
        same_facing && pair_at(level, dimension, candidate).is_none_or(|own| !valid_partner(level, blocks, dimension, kind, candidate, own))
    })
}

fn pair_with(level: &mut dyn DimensionAccessMut, blocks: &BlockRegistry, dimension: DimensionId, placed_block: BlockId, position: IVec3, neighbour: IVec3) -> Option<()> {
    let neighbour_block = level.get_block(dimension, neighbour.into(), 0)?;

    let mut lead_tag = match level.get_block_entity(dimension, neighbour.into()) {
        Some(nbtx::Value::Compound(tag)) => tag.clone(),
        _ => fresh_tag(blocks, neighbour_block, neighbour)?,
    };
    insert_pair(&mut lead_tag, ChestPair { lead: true, partner: position });
    let mut follower_tag = fresh_tag(blocks, placed_block, position)?;
    insert_pair(&mut follower_tag, ChestPair { lead: false, partner: neighbour });
    level.set_block_entity(dimension, neighbour.into(), nbtx::Value::Compound(lead_tag));
    level.set_block_entity(dimension, position.into(), nbtx::Value::Compound(follower_tag));
    Some(())
}

pub fn orient_placed_containers(
    mut reader: MessageReader<BlockPlaced>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: DimensionsMut,
    blocks: Res<BlockRegistry>,
    mut block_writer: MessageWriter<BlockUpdated>,
) {
    for message in reader.read() {
        let Some(kind) = ContainerKind::of(&blocks, message.block_id) else { continue };
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let (dimension, position) = (*dimension, message.position);
        if let Some(oriented) = oriented_block(&blocks, message.block_id, kind, transform.rotation.x, transform.rotation.y)
            && level.get_block(dimension, position.into(), 0) == Some(message.block_id)
        {
            level.set_block_keeping_entity(dimension, position.into(), 0, oriented, &mut block_writer);
        }
    }
}

pub fn pair_placed_containers(
    mut reader: MessageReader<BlockPlaced>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: DimensionsMut,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    mut store: ResMut<ActiveBlockEntities>,
    mut changed: MessageWriter<BlockEntityChanged>,
) {
    for message in reader.read() {
        let Some(kind) = ContainerKind::of(&blocks, message.block_id).filter(|kind| kind.pairs()) else {
            continue;
        };
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let (dimension, position) = (*dimension, message.position);
        let Some(placed) = level.get_block(dimension, position.into(), 0).filter(|&block| ContainerKind::of(&blocks, block) == Some(kind)) else {
            continue;
        };
        let Some(neighbour) = pair_partner(&level, &blocks, dimension, kind, position, chest_facing(transform.rotation.y)) else {
            continue;
        };
        let neighbour_key = BlockEntityKey::new(dimension, neighbour);
        if let Some(neighbour_block) = level.get_block(dimension, neighbour.into(), 0)
            && let Some(nbt) = store.take_as_nbt(&level, &blocks, &items, &recipes, neighbour_key, neighbour_block)
        {
            level.set_block_entity(dimension, neighbour.into(), nbt);
        }
        if pair_with(&mut level, &blocks, dimension, placed, position, neighbour).is_none() {
            continue;
        }
        for position in [neighbour, position] {
            store.take(&BlockEntityKey::new(dimension, position));
            changed.write(BlockEntityChanged { dimension_id: dimension, position });
        }
    }
}

pub struct ContainerPlugin;

impl Plugin for ContainerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowBehaviors>().add_message::<BlockEntityChanged>().add_message::<BlockContainerChanged>();
        let behavior: Arc<dyn BlockEntityBehavior> = Arc::new(ChestBehavior);
        let mut behaviors = app.world_mut().resource_mut::<BlockEntityBehaviors>();
        for id in CHEST_ENTITY_IDS {
            behaviors.register(id, behavior.clone());
        }
        app.add_systems(Blocks, unpair_broken_chests.in_set(BlockStage::Entities).before(BlockEntitySystems))
            .add_systems(Players, (orient_placed_containers, pair_placed_containers).in_set(BlockEditStage::Done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::window_component::WindowComponent;
    use crate::inventory::window::test_support::Harness;
    use crate::level::level::resolve_block_tag;
    use crate::level::{Dimension, levels};
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_vanilla_data::window_kind;

    fn base_tag(blocks: &BlockRegistry, name: &str, position: IVec3) -> nbtx::Compound {
        let block = blocks.get_block_id(name).unwrap();
        blocks.component::<BlockEntityComponent>(block).unwrap().base_tag(position.x, position.y, position.z)
    }

    fn chest_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry) -> Inventory {
        container_from_nbt(nbt, CHEST_SIZE, items, &|tag| resolve_block_tag(None, tag))
    }

    fn registries() -> (ItemRegistry, BlockRegistry) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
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
                block_runtime_id: stone_block.raw(),
                data: Some(Box::new(crate::item::item_data::ItemData {
                    damage: 4,
                    lore: vec!["line".to_string()],
                    ..Default::default()
                })),
            },
        );

        let nbt = container_to_nbt(base_tag(&blocks, "minecraft:chest", IVec3::new(3, 70, -5)), None, &inventory, &items, &blocks);
        let nbtx::Value::Compound(tag) = &nbt else { panic!("chest nbt is a compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Chest".into())));
        assert_eq!(tag.get("x".as_bytes()), Some(&nbtx::Value::Int(3)));
        assert_eq!(tag.get("y".as_bytes()), Some(&nbtx::Value::Int(70)));
        assert_eq!(tag.get("z".as_bytes()), Some(&nbtx::Value::Int(-5)));
        assert!(tag.get("pairx".as_bytes()).is_none());

        let restored = chest_from_nbt(&nbt, &items);
        assert_eq!(restored.size(), CHEST_SIZE);
        assert_eq!(restored.slots(), inventory.slots());
    }

    #[test]
    fn chest_nbt_survives_the_wire_format() {
        let (items, blocks) = registries();
        let mut inventory = Inventory::new(CHEST_SIZE);
        inventory.set(5, stack(&items, "minecraft:apple", 3));

        let nbt = container_to_nbt(base_tag(&blocks, "minecraft:chest", IVec3::new(1, 2, 3)), None, &inventory, &items, &blocks);
        let bytes = nbtx::to_le_bytes(&nbt).expect("serializes");
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).expect("deserializes");

        assert_eq!(chest_from_nbt(&decoded, &items).slots(), inventory.slots());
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

        let restored = chest_from_nbt(&nbtx::Value::Compound(tag), &items);

        assert!(restored.slots().iter().all(ItemStack::is_empty));
    }

    fn kind_named(blocks: &BlockRegistry, name: &str) -> Option<ContainerKind> {
        ContainerKind::of(blocks, blocks.get_block_id(name).unwrap())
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
        assert_eq!(kind_named(&blocks, "minecraft:ender_chest").unwrap().sharing, InventorySharing::PerPlayer);
        assert!(kind_named(&blocks, "minecraft:chest").unwrap().pairs());
        assert!(kind_named(&blocks, "minecraft:trapped_chest").unwrap().pairs());
        let opening = |name: &str| blocks.component::<WindowComponent>(blocks.get_block_id(name).unwrap()).unwrap().opening.clone();
        assert!(matches!(opening("minecraft:barrel"), Some(OpeningFeedback::OpenBit(_))));
        assert!(matches!(opening("minecraft:chest"), Some(OpeningFeedback::Lid(_))));
    }

    #[test]
    fn block_entity_ids_follow_vanilla() {
        let (_, blocks) = registries();
        let id = |name: &str| blocks.component::<BlockEntityComponent>(blocks.get_block_id(name).unwrap()).unwrap().id.to_string();
        assert_eq!(id("minecraft:chest"), "Chest");
        assert_eq!(id("minecraft:trapped_chest"), "Chest");
        assert_eq!(id("minecraft:barrel"), "Barrel");
        assert_eq!(id("minecraft:ender_chest"), "EnderChest");
    }

    #[test]
    fn paired_chests_each_store_their_own_slots() {
        let (items, blocks) = registries();
        let mut lead_inventory = Inventory::new(CHEST_SIZE);
        lead_inventory.set(3, stack(&items, "minecraft:apple", 2));
        let mut follower_inventory = Inventory::new(CHEST_SIZE);
        follower_inventory.set(5, stack(&items, "minecraft:stone", 7));
        let lead_at = IVec3::new(0, 64, 0);
        let follower_at = IVec3::new(1, 64, 0);

        let lead = container_to_nbt(
            base_tag(&blocks, "minecraft:chest", lead_at),
            Some(ChestPair { lead: true, partner: follower_at }),
            &lead_inventory,
            &items,
            &blocks,
        );
        let follower = container_to_nbt(
            base_tag(&blocks, "minecraft:chest", follower_at),
            Some(ChestPair { lead: false, partner: lead_at }),
            &follower_inventory,
            &items,
            &blocks,
        );

        assert_eq!(chest_pair(&lead), Some(ChestPair { lead: true, partner: follower_at }));
        assert_eq!(chest_pair(&follower), Some(ChestPair { lead: false, partner: lead_at }));
        let nbtx::Value::Compound(tag) = &lead else { panic!("compound") };
        assert_eq!(tag.get("pairlead".as_bytes()), Some(&nbtx::Value::Byte(1)));
        assert_eq!(tag.get("pairx".as_bytes()), Some(&nbtx::Value::Int(1)));
        assert_eq!(tag.get("pairz".as_bytes()), Some(&nbtx::Value::Int(0)));
        assert_eq!(chest_from_nbt(&lead, &items).slots(), lead_inventory.slots());
        assert_eq!(chest_from_nbt(&follower, &items).slots(), follower_inventory.slots());
    }

    #[test]
    fn chests_face_the_player_and_pair_across_their_front() {
        assert_eq!(chest_facing(0.0), "north");
        assert_eq!(chest_facing(90.0), "east");
        assert_eq!(chest_facing(180.0), "south");
        assert_eq!(chest_facing(270.0), "west");
        assert_eq!(pair_sides("north"), [IVec3::X, IVec3::NEG_X]);
        assert_eq!(pair_sides("south"), [IVec3::X, IVec3::NEG_X]);
        assert_eq!(pair_sides("east"), [IVec3::NEG_Z, IVec3::Z]);
        assert_eq!(pair_sides("west"), [IVec3::NEG_Z, IVec3::Z]);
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
            let kind = ContainerKind::of(&blocks, block).unwrap();
            for yaw in [0.0, 90.0, 180.0, 270.0] {
                let id = oriented_block(&blocks, block, kind, 0.0, yaw).expect("oriented block");
                assert_eq!(ContainerKind::of(&blocks, id), Some(kind));
                assert_eq!(facing_of(&blocks, id).as_deref(), Some(chest_facing(yaw)));
            }
        }
        let block = blocks.get_block_id("minecraft:barrel").unwrap();
        let barrel = oriented_block(&blocks, block, ContainerKind::of(&blocks, block).unwrap(), 80.0, 0.0).expect("barrel");
        assert_eq!(ContainerKind::of(&blocks, barrel), ContainerKind::of(&blocks, block));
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

    const LEAD: IVec3 = IVec3::new(4, 10, 4);
    const FOLLOWER: IVec3 = IVec3::new(5, 10, 4);

    fn paired_dimension(blocks: &BlockRegistry) -> Dimension {
        let mut level = crate::block_edit::tests::flat_dimension(blocks);
        let chest = oriented_block(
            blocks,
            blocks.get_block_id("minecraft:chest").unwrap(),
            ContainerKind::of(blocks, blocks.get_block_id("minecraft:chest").unwrap()).unwrap(),
            0.0,
            0.0,
        )
        .unwrap();
        for position in [LEAD, FOLLOWER] {
            assert!(level.set_block(position.into(), 0, chest));
        }
        for (position, pair) in [(LEAD, ChestPair { lead: true, partner: FOLLOWER }), (FOLLOWER, ChestPair { lead: false, partner: LEAD })] {
            let mut tag = fresh_tag(blocks, chest, position).unwrap();
            insert_pair(&mut tag, pair);
            level.set_block_entity(position.into(), nbtx::Value::Compound(tag));
        }
        level
    }

    #[test]
    fn a_chest_left_with_a_stale_pair_pairs_again() {
        let (_, blocks) = registries();
        let mut level = paired_dimension(&blocks);
        let chest = level.get_block(FOLLOWER.into(), 0).unwrap();
        let air = blocks.air();
        assert!(level.set_block(FOLLOWER.into(), 0, air));
        level.remove_block_entity(FOLLOWER.into());
        assert!(level.set_block(FOLLOWER.into(), 0, chest));

        let kind = ContainerKind::of(&blocks, chest).unwrap();
        let facing = facing_of(&blocks, chest).unwrap();
        assert_eq!(try_pair(&mut level, &blocks, DimensionId(0), kind, chest, FOLLOWER, &facing), Some(LEAD));
        assert_eq!(valid_pair(&level, &blocks, DimensionId(0), kind, FOLLOWER).map(|pair| pair.partner), Some(LEAD));
    }

    #[test]
    fn a_pair_resolves_to_its_lead_and_follower_whichever_half_is_clicked() {
        let (_, blocks) = registries();
        let level = paired_dimension(&blocks);
        let key = |position| BlockEntityKey::new(DimensionId(0), position);

        for clicked in [LEAD, FOLLOWER] {
            assert_eq!(resolve_keys(&level, &blocks, DimensionId(0), clicked), Some((key(LEAD), Some(key(FOLLOWER)))));
        }

        let ender = blocks.get_block_id("minecraft:ender_chest").unwrap();
        let mut level = level;
        let spot = IVec3::new(8, 10, 8);
        assert!(level.set_block(spot.into(), 0, ender));
        assert_eq!(resolve_keys(&level, &blocks, DimensionId(0), spot), Some((key(spot), None)));
    }

    #[test]
    fn each_half_of_a_pair_owns_its_own_slots() {
        let (items, blocks) = registries();
        let recipes = RecipeRegistry::vanilla(&items);
        let level = paired_dimension(&blocks);
        let chest = level.get_block(LEAD.into(), 0).unwrap();
        let size_at = |position: IVec3| {
            let ctx = BlockEntityContext {
                blocks: &blocks,
                items: &items,
                recipes: &recipes,
                level: &level,
                dimension: DimensionId(0),
                position,
                block_id: chest,
            };
            ChestBehavior.create(level.get_block_entity(position.into()), &ctx).inventory().unwrap().size()
        };
        assert_eq!(size_at(LEAD), CHEST_SIZE);
        assert_eq!(size_at(FOLLOWER), CHEST_SIZE);
    }

    const SPOT: IVec3 = IVec3::new(8, 10, 8);

    fn chest_harness(extra: impl FnOnce(&BlockRegistry, &mut Dimension)) -> Harness {
        let mut windows = WindowBehaviors::default();
        windows.register(window_kind::CHEST, Arc::new(ChestWindow));
        windows.register(window_kind::ENDER_CHEST, Arc::new(EnderChestWindow));
        let mut behaviors = BlockEntityBehaviors::default();
        behaviors.register("Chest", Arc::new(ChestBehavior));
        behaviors.register("Barrel", Arc::new(ChestBehavior));
        let mut harness = Harness::new(
            |blocks| {
                let mut dimension = paired_dimension(blocks);
                extra(blocks, &mut dimension);
                dimension
            },
            windows,
            behaviors,
        );
        harness.world.init_resource::<bevy_ecs::message::Messages<crate::world::block_entity::BlockEntityUpdated>>();
        harness.world.init_resource::<bevy_ecs::message::Messages<crate::inventory::window::WindowRefreshRequest>>();
        harness
    }

    fn close_window_of(harness: &mut Harness, viewer: Entity) {
        let id = harness.open_window(viewer).unwrap().id.0 as u32;
        harness.world.write_message(crate::inventory::window::WindowCloseRequest { entity: viewer, window: id });
    }

    #[test]
    fn opening_a_double_chest_lifts_both_lids_once_and_the_last_viewer_lowers_them() {
        let mut harness = chest_harness(|_, _| {});
        let (first, second) = (harness.viewer_near(LEAD), harness.viewer_near(FOLLOWER));
        let key = |position| BlockEntityKey::new(DimensionId(0), position);
        let opened: Vec<Entity> = [(first, LEAD), (second, FOLLOWER)]
            .into_iter()
            .map(|(viewer, clicked)| harness.open(viewer, clicked).expect("opens"))
            .collect();
        for window in &opened {
            assert_eq!(harness.world.get::<BlockWindow>(*window), Some(&BlockWindow(key(LEAD))));
            assert_eq!(harness.world.get::<PairedWith>(*window), Some(&PairedWith(key(FOLLOWER))));
        }
        assert_eq!(harness.events(), vec![(LEAD, 1), (FOLLOWER, 1)]);

        close_window_of(&mut harness, first);
        harness.tick();
        assert_eq!(harness.events().len(), 2);
        close_window_of(&mut harness, second);
        harness.tick();
        assert_eq!(harness.events(), vec![(LEAD, 1), (FOLLOWER, 1), (LEAD, 0), (FOLLOWER, 0)]);
    }

    #[test]
    fn a_double_chest_window_joins_and_splits_the_two_halves_and_marks_both_for_the_editor() {
        let mut harness = chest_harness(|_, _| {});
        let viewer = harness.viewer_near(LEAD);
        let window = harness.open(viewer, FOLLOWER).expect("opens");
        let (lead, follower) = (BlockEntityKey::new(DimensionId(0), LEAD), BlockEntityKey::new(DimensionId(0), FOLLOWER));
        let apple = harness.stack("minecraft:apple", 3);
        let stone = harness.stack("minecraft:stone", 5);
        {
            let mut store = harness.world.resource_mut::<ActiveBlockEntities>();
            store.inventory_mut(&lead).unwrap().set(2, apple.clone());
            store.inventory_mut(&follower).unwrap().set(4, stone.clone());
        }

        let joined = ChestWindow.inventory(&harness.world, window).unwrap();
        assert_eq!(joined.size(), DOUBLE_CHEST_SIZE);
        assert_eq!(joined.get(2).unwrap().id, apple.id);
        assert_eq!(joined.get(CHEST_SIZE + 4).unwrap().id, stone.id);

        let mut edited = joined;
        edited.set(0, harness.stack("minecraft:dirt", 1));
        edited.set(CHEST_SIZE + 4, harness.stack("minecraft:coal", 2));
        ChestWindow.commit(&mut harness.world, window, edited);
        let store = harness.world.resource::<ActiveBlockEntities>();
        assert_eq!(store.inventory(&lead).unwrap().get(0).unwrap().count, 1);
        assert_eq!(store.inventory(&follower).unwrap().get(4).unwrap().count, 2);
        assert_eq!(store.editors_of(&lead), vec![viewer]);
        assert_eq!(store.editors_of(&follower), vec![viewer]);
    }

    #[test]
    fn an_edit_of_either_half_refreshes_both_viewers_but_not_the_editor() {
        use crate::inventory::window::WindowRefreshRequest;
        use crate::world::block_entity::{BlockEntityChanges, BlockEntityUpdated};
        let mut harness = chest_harness(|_, _| {});
        let (first, second) = (harness.viewer_near(LEAD), harness.viewer_near(FOLLOWER));
        harness.open(first, LEAD).unwrap();
        harness.open(second, FOLLOWER).unwrap();
        let follower = BlockEntityKey::new(DimensionId(0), FOLLOWER);
        harness.world.write_message(BlockEntityUpdated {
            key: follower,
            changed: BlockEntityChanges::default(),
            editors: vec![first],
            sounds: Vec::new(),
        });
        harness.world.run_system_once(crate::inventory::block_window::relay_block_window_updates).unwrap();
        let refreshed: Vec<(Entity, bool)> = harness
            .world
            .resource::<bevy_ecs::message::Messages<WindowRefreshRequest>>()
            .iter_current_update_messages()
            .map(|refresh| (refresh.viewer, refresh.slots))
            .collect();
        assert_eq!(refreshed, vec![(second, true)]);
    }

    #[test]
    fn breaking_one_half_closes_the_window_of_both_viewers() {
        let mut harness = chest_harness(|_, _| {});
        let (first, second) = (harness.viewer_near(LEAD), harness.viewer_near(FOLLOWER));
        harness.open(first, LEAD).unwrap();
        harness.open(second, FOLLOWER).unwrap();
        let air = harness.world.resource::<BlockRegistry>().air();
        {
            let mut level = levels::dimension_mut(&mut harness.world, DimensionId(0)).unwrap();
            assert!(level.set_block(FOLLOWER.into(), 0, air));
            level.remove_block_entity(FOLLOWER.into());
        }
        harness.update();
        let closed = harness.closed();
        assert_eq!(closed.len(), 2);
        assert!(closed.iter().all(|closed| closed.cause == crate::inventory::window::WindowCloseCause::Unreachable));
        harness.cleanup();
        assert!(harness.window_of(first).is_none() && harness.window_of(second).is_none());
    }

    #[test]
    fn an_ender_chest_shows_each_viewer_its_own_inventory_and_never_marks_the_block_edited() {
        let ender = |blocks: &BlockRegistry, level: &mut Dimension| {
            let id = blocks.get_block_id("minecraft:ender_chest").unwrap();
            assert!(level.set_block(SPOT.into(), 0, id));
        };
        let mut harness = chest_harness(ender);
        let (first, second) = (harness.viewer_near(SPOT), harness.viewer_near(SPOT));
        let gold = harness.stack("minecraft:gold_ingot", 4);
        harness.world.get_mut::<EnderChest>(first).unwrap().0.set(0, gold.clone());
        let (a, b) = (harness.open(first, SPOT).expect("opens"), harness.open(second, SPOT).expect("opens"));

        assert_eq!(EnderChestWindow.inventory(&harness.world, a).unwrap().get(0).unwrap().id, gold.id);
        assert!(EnderChestWindow.inventory(&harness.world, b).unwrap().get(0).is_none_or(ItemStack::is_empty));
        assert_eq!(harness.events(), vec![(SPOT, 1)]);

        let mut edited = EnderChestWindow.inventory(&harness.world, b).unwrap();
        edited.set(1, harness.stack("minecraft:apple", 2));
        EnderChestWindow.commit(&mut harness.world, b, edited);
        assert_eq!(harness.world.get::<EnderChest>(second).unwrap().0.get(1).unwrap().count, 2);
        assert!(harness.world.get::<EnderChest>(first).unwrap().0.get(1).is_none_or(ItemStack::is_empty));
        assert!(harness.world.resource::<ActiveBlockEntities>().editors_of(&BlockEntityKey::new(DimensionId(0), SPOT)).is_empty());
    }

    #[test]
    fn barrels_swap_their_open_bit_and_play_their_sounds() {
        let (_, blocks) = registries();
        let barrel = blocks.get_block_id("minecraft:barrel").unwrap();
        let closed = oriented_block(&blocks, barrel, ContainerKind::of(&blocks, barrel).unwrap(), 0.0, 0.0).unwrap();
        let mut harness = chest_harness(|_, level| {
            assert!(level.set_block(SPOT.into(), 0, closed));
        });
        let viewer = harness.viewer_near(SPOT);
        harness.open(viewer, SPOT).expect("opens");
        let opened = levels::dimension(&harness.world, DimensionId(0)).and_then(|dimension| dimension.get_block(SPOT.into(), 0)).unwrap();
        assert_ne!(opened, closed);
        close_window_of(&mut harness, viewer);
        harness.tick();
        assert_eq!(
            levels::dimension(&harness.world, DimensionId(0)).and_then(|dimension| dimension.get_block(SPOT.into(), 0)).unwrap(),
            closed
        );
        let sounds: Vec<String> = harness
            .world
            .resource::<bevy_ecs::message::Messages<crate::level::LevelSoundRequest>>()
            .iter_current_update_messages()
            .map(|sound| sound.name.to_string())
            .collect();
        assert_eq!(sounds, vec!["block.barrel.open", "block.barrel.close"]);
    }

    #[test]
    fn a_double_chest_plays_its_lid_sounds_at_the_lead() {
        let mut harness = chest_harness(|_, _| {});
        let viewer = harness.viewer_near(LEAD);
        harness.open(viewer, FOLLOWER).expect("opens");
        close_window_of(&mut harness, viewer);
        harness.tick();
        let sounds: Vec<String> = harness
            .world
            .resource::<bevy_ecs::message::Messages<crate::level::LevelSoundRequest>>()
            .iter_current_update_messages()
            .map(|sound| sound.name.to_string())
            .collect();
        assert_eq!(sounds, vec!["chest.open", "chest.closed"]);
    }

    #[test]
    fn loot_table_and_seed_survive_a_chest_state_round_trip() {
        let (items, blocks) = registries();
        let recipes = RecipeRegistry::vanilla(&items);
        let mut level = crate::block_edit::tests::flat_dimension(&blocks);
        let chest = blocks.get_block_id("minecraft:chest").unwrap();
        let position = IVec3::new(4, 10, 4);
        assert!(level.set_block(position.into(), 0, chest));

        let mut tag = base_tag(&blocks, "minecraft:chest", position);
        tag.insert("LootTable".into(), nbtx::Value::String("minecraft:chests/igloo_chest".into()));
        tag.insert("LootTableSeed".into(), nbtx::Value::Int(42));
        tag.insert("Items".into(), slots_to_nbt(&[]));
        let nbt = nbtx::Value::Compound(tag);

        let ctx = BlockEntityContext {
            blocks: &blocks,
            items: &items,
            recipes: &recipes,
            level: &level,
            dimension: DimensionId(0),
            position,
            block_id: chest,
        };
        let saved = ChestBehavior.create(Some(&nbt), &ctx).to_nbt(&ctx);
        let nbtx::Value::Compound(tag) = &saved else { panic!("compound") };
        assert_eq!(tag.get("LootTable".as_bytes()), Some(&nbtx::Value::String("minecraft:chests/igloo_chest".into())));
        assert_eq!(tag.get("LootTableSeed".as_bytes()), Some(&nbtx::Value::Int(42)));

        let plain = ChestBehavior.create(None, &ctx).to_nbt(&ctx);
        let nbtx::Value::Compound(tag) = &plain else { panic!("compound") };
        assert!(tag.get("LootTable".as_bytes()).is_none());
        assert!(tag.get("LootTableSeed".as_bytes()).is_none());
    }
}
