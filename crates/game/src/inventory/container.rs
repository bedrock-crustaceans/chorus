use crate::actor::item::spawn_item;
use crate::block::BlockId;
use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use crate::block::component::window_component::{OpeningFeedback, WindowComponent};
use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockEditStage, BlockPlaced};
use crate::inventory::block_window::{self, BlockWindow, WindowContainers};
use crate::inventory::net::inventory_content_packet;
use crate::inventory::window::{WindowBehavior, WindowBehaviors, WindowEffect, WindowOf};
use crate::inventory::{EnderChest, Inventory};
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntity, BlockEntityAt, BlockEntityOf, BlockEntityPlugin, BlockEntitySyncPlugin, Destroyed, Stored, block_entity_at};
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::level::{Dimension, DimensionAccess, DimensionId, Dimensions, levels};
use crate::player::persistence::{restore_slots, stored_slots};
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::Players;
use crate::server::ServerState;
use crate::world::block_entity::BlockEntityKey;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Component, Entity, Insert, IntoScheduleConfigs, Query, Res, ResMut, World};
use glam::{IVec3, Vec3};

pub const CHEST_SIZE: usize = CHEST_SLOTS as usize;
pub const DOUBLE_CHEST_SIZE: usize = CHEST_SIZE * 2;

const ITEMS: &str = "Items";
const PAIR_LEAD: &str = "pairlead";
const PAIR_X: &str = "pairx";
const PAIR_Z: &str = "pairz";
const STORED_EXPERIENCE: &str = "StoredXPInt";
const LEGACY_STORED_EXPERIENCE: &str = "StoredXP";
const LID_EVENT: i32 = 1;
const CARDINAL_DIRECTION: &str = "minecraft:cardinal_direction";
const FACING_DIRECTION: &str = "facing_direction";
const OPEN_BIT: &str = "open_bit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerKind {
    block: BlockId,
    sharing: InventorySharing,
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

#[derive(Component, Clone)]
pub struct Container {
    pub slots: Inventory,
    originals: Vec<Option<(ItemStack, nbtx::Compound)>>,
}

impl PartialEq for Container {
    fn eq(&self, other: &Self) -> bool {
        self.slots.slots() == other.slots.slots() && (0..self.slots.size()).all(|slot| self.slots.stack_id(slot) == other.slots.stack_id(slot))
    }
}

impl Container {
    pub fn new(size: usize) -> Self {
        Self {
            slots: Inventory::new(size),
            originals: vec![None; size],
        }
    }

    pub fn load(data: &InventoryComponent, stored: &Stored, items: Res<ItemRegistry>) -> Option<Self> {
        if data.sharing == InventorySharing::PerPlayer {
            return None;
        }
        Some(Self::restored(usize::from(data.slots), stored, &items))
    }

    pub fn restored(size: usize, stored: &Stored, items: &ItemRegistry) -> Self {
        let mut container = Self::new(size);
        let Some(tag) = stored.nbt else { return container };
        restore_slots(&slots_from_nbt(tag, ITEMS), &mut container.slots, items, &|tag| stored.resolve_block_tag(tag));
        if let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get(ITEMS.as_bytes()) {
            for entry in entries {
                let Some(nbtx::Value::Byte(slot)) = entry.get("Slot".as_bytes()) else { continue };
                let slot = *slot as u8 as usize;
                if let (Some(stack), Some(original)) = (container.slots.get(slot), container.originals.get_mut(slot)) {
                    *original = Some((stack.clone(), entry.clone()));
                }
            }
        }
        container
    }

    pub fn save(&self, tag: &mut nbtx::Compound, (items, blocks): (Res<ItemRegistry>, Res<BlockRegistry>)) {
        let nbtx::Value::List(nbtx::ValueList::Compound(mut entries)) = slots_to_nbt(&stored_slots(&self.slots, &items, &blocks)) else {
            return;
        };
        for entry in &mut entries {
            let Some(nbtx::Value::Byte(slot)) = entry.get("Slot".as_bytes()) else { continue };
            let slot = *slot as u8 as usize;
            if let (Some(Some((loaded, original))), Some(current)) = (self.originals.get(slot), self.slots.get(slot))
                && loaded == current
            {
                *entry = original.clone();
            }
        }
        tag.insert(ITEMS.into(), nbtx::Value::List(nbtx::ValueList::Compound(entries)));
    }

    pub fn drops(&self) -> impl Iterator<Item = &ItemStack> {
        self.slots.slots().iter().filter(|stack| !stack.is_empty())
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChestPair {
    pub lead: bool,
    pub partner: IVec3,
}

impl ChestPair {
    pub fn load(data: &InventoryComponent, stored: &Stored) -> Option<Self> {
        if data.sharing != InventorySharing::Paired {
            return None;
        }
        let (Some(nbtx::Value::Int(x)), Some(nbtx::Value::Int(z))) = (stored.get(PAIR_X), stored.get(PAIR_Z)) else {
            return None;
        };
        Some(Self {
            lead: matches!(stored.get(PAIR_LEAD), Some(nbtx::Value::Byte(lead)) if *lead != 0),
            partner: IVec3::new(*x, stored.pos.y, *z),
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(PAIR_LEAD.into(), nbtx::Value::Byte(i8::from(self.lead)));
        tag.insert(PAIR_X.into(), nbtx::Value::Int(self.partner.x));
        tag.insert(PAIR_Z.into(), nbtx::Value::Int(self.partner.z));
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredExperience(pub i32);

impl StoredExperience {
    pub fn load(_: &FurnaceComponent, stored: &Stored) -> Option<Self> {
        let amount = match (stored.get(STORED_EXPERIENCE), stored.get(LEGACY_STORED_EXPERIENCE)) {
            (Some(nbtx::Value::Int(amount)), _) => *amount,
            (_, Some(nbtx::Value::Short(amount))) => i32::from(*amount),
            _ => 0,
        };
        Some(Self(amount.max(0)))
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(STORED_EXPERIENCE.into(), nbtx::Value::Int(self.0));
    }
}

fn kind_at(level: &Dimension, blocks: &BlockRegistry, position: IVec3) -> Option<ContainerKind> {
    level.get_block(position.into(), 0).and_then(|block| ContainerKind::of(blocks, block))
}

fn adjacent(a: IVec3, b: IVec3) -> bool {
    a.y == b.y && (a.x - b.x).abs() + (a.z - b.z).abs() == 1
}

pub struct PairView<'a> {
    pub level: &'a Dimension,
    pub blocks: &'a BlockRegistry,
    pub pair_at: &'a dyn Fn(IVec3) -> Option<ChestPair>,
}

impl PairView<'_> {
    fn kind_at(&self, position: IVec3) -> Option<ContainerKind> {
        kind_at(self.level, self.blocks, position)
    }

    fn valid_partner(&self, kind: ContainerKind, position: IVec3, own: ChestPair) -> bool {
        adjacent(own.partner, position) && self.kind_at(own.partner) == Some(kind) && (self.pair_at)(own.partner).is_some_and(|other| other.partner == position && other.lead != own.lead)
    }

    pub fn valid_pair(&self, position: IVec3) -> Option<ChestPair> {
        let kind = self.kind_at(position).filter(|kind| kind.pairs())?;
        (self.pair_at)(position).filter(|own| self.valid_partner(kind, position, *own))
    }

    pub fn halves(&self, position: IVec3) -> Option<(IVec3, Option<IVec3>)> {
        self.kind_at(position)?;
        Some(match self.valid_pair(position) {
            Some(own) if own.lead => (position, Some(own.partner)),
            Some(own) => (own.partner, Some(position)),
            None => (position, None),
        })
    }

    fn partner_for(&self, kind: ContainerKind, position: IVec3, facing: &str) -> Option<IVec3> {
        pair_sides(facing).into_iter().map(|side| position + side).find(|&candidate| {
            let same_facing = self
                .level
                .get_block(candidate.into(), 0)
                .is_some_and(|block| ContainerKind::of(self.blocks, block) == Some(kind) && facing_of(self.blocks, block).as_deref() == Some(facing));
            same_facing && (self.pair_at)(candidate).is_none_or(|own| !self.valid_partner(kind, candidate, own))
        })
    }
}

pub fn world_pair_view<R>(world: &World, dimension: DimensionId, read: impl FnOnce(&PairView) -> R) -> Option<R> {
    let level = levels::dimension(world, dimension)?;
    let pair_at = |position: IVec3| block_entity_at(world, dimension, position).and_then(|entity| world.get::<ChestPair>(entity)).copied();
    Some(read(&PairView {
        level,
        blocks: world.resource::<BlockRegistry>(),
        pair_at: &pair_at,
    }))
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

fn resolve_halves(world: &World, key: BlockEntityKey) -> Option<(IVec3, Option<IVec3>)> {
    world_pair_view(world, key.dimension, |view| view.halves(key.position)).flatten()
}

fn container_anchor(world: &World, window: Entity) -> Option<BlockEntityKey> {
    world.get::<BlockWindow>(window).map(|block| block.0)
}

fn open_container(world: &mut World, window: Entity) -> bool {
    let Some(clicked) = container_anchor(world, window) else {
        return false;
    };
    let Some((lead, follower)) = resolve_halves(world, clicked) else {
        return false;
    };
    let entity_of = |position: IVec3| block_entity_at(world, clicked.dimension, position).filter(|entity| world.get::<Container>(*entity).is_some());
    let Some(lead_entity) = entity_of(lead) else {
        return false;
    };
    let follower_entity = match follower {
        Some(follower) => match entity_of(follower) {
            Some(entity) => Some(entity),
            None => return false,
        },
        None => None,
    };
    world
        .entity_mut(window)
        .insert((BlockWindow(BlockEntityKey::new(clicked.dimension, lead)), WindowContainers::new(lead_entity, follower_entity)));
    block_window::refresh_seen(world, window);
    true
}

fn container_is_valid(world: &World, window: Entity) -> bool {
    let (Some(anchor), Some(containers)) = (container_anchor(world, window), world.get::<WindowContainers>(window)) else {
        return false;
    };
    let Some((lead, follower)) = resolve_halves(world, anchor) else {
        return false;
    };
    let entity_of = |position: IVec3| block_entity_at(world, anchor.dimension, position);
    block_window::is_valid(world, window) && lead == anchor.position && entity_of(lead) == Some(containers.lead) && follower.map(entity_of) == containers.follower.map(Some)
}

fn container_feedback(world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
    let Some(anchor) = container_anchor(world, window) else {
        return Vec::new();
    };
    let blocks = world.resource::<BlockRegistry>();
    let Some(level) = levels::dimension(world, anchor.dimension) else {
        return Vec::new();
    };
    let Some((lead, follower)) = resolve_halves(world, anchor) else {
        return Vec::new();
    };
    let Some(block) = level.get_block(anchor.position.into(), 0) else {
        return Vec::new();
    };
    let Some(opening) = blocks.component::<WindowComponent>(block).and_then(|component| component.opening.clone()) else {
        return Vec::new();
    };
    let key = |position| BlockEntityKey::new(anchor.dimension, position);
    let mut effects: Vec<WindowEffect> = match opening {
        OpeningFeedback::Lid(_) => std::iter::once(lead)
            .chain(follower)
            .map(|position| WindowEffect::BlockEvent {
                at: key(position),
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

fn container_viewing(world: &World, window: Entity, viewers: usize) -> Vec<WindowEffect> {
    let Some(anchor) = container_anchor(world, window) else {
        return Vec::new();
    };
    let Some((lead, follower)) = resolve_halves(world, anchor) else {
        return Vec::new();
    };
    std::iter::once(lead)
        .chain(follower)
        .map(|position| WindowEffect::Viewers {
            at: BlockEntityKey::new(anchor.dimension, position),
            viewers,
        })
        .collect()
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
        block_window::container_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_containers(world, window, edited);
    }

    fn effects(&self, world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
        container_feedback(world, window, open)
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        block_window::co_viewers(world, window)
    }

    fn viewing(&self, world: &World, window: Entity, viewers: usize) -> Vec<WindowEffect> {
        container_viewing(world, window, viewers)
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
        owned && container_anchor(world, window).is_some_and(|anchor| resolve_halves(world, anchor).is_some())
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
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
        block_window::container_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_containers(world, window, edited);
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

pub fn drop_container_items(
    destroyed: On<Insert<Destroyed>>,
    containers: Query<(&Container, &BlockEntity, &BlockEntityOf)>,
    dimensions: Query<&Dimension>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Ok((container, at, of)) = containers.get(destroyed.entity) else { return };
    let Ok(dimension) = dimensions.get(of.0) else { return };
    for stack in container.drops() {
        spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack.clone()), at.pos.as_vec3() + Vec3::splat(0.5), dimension.id());
    }
}

pub fn unpair_destroyed_chest(destroyed: On<Insert<Destroyed>>, chests: Query<(&ChestPair, &BlockEntity, &BlockEntityOf)>, dimensions: Query<&Dimension>, at: BlockEntityAt, mut commands: Commands) {
    let Ok((pair, own, of)) = chests.get(destroyed.entity) else { return };
    let Ok(dimension) = dimensions.get(of.0) else { return };
    let Some(partner) = at.get(dimension.id(), pair.partner) else { return };
    if chests.get(partner).is_ok_and(|(other, _, _)| other.partner == own.pos) {
        commands.entity(partner).try_remove::<ChestPair>();
    }
}

pub fn pair_placed_containers(
    mut reader: MessageReader<BlockPlaced>,
    players: Query<&DimensionId>,
    level: Dimensions,
    blocks: Res<BlockRegistry>,
    at: BlockEntityAt,
    pairs: Query<&ChestPair>,
    mut commands: Commands,
) {
    for message in reader.read() {
        let Some(kind) = ContainerKind::of(&blocks, message.block_id).filter(|kind| kind.pairs()) else {
            continue;
        };
        let Ok(&dimension) = players.get(message.entity) else { continue };
        let Some(region) = level.dimension(dimension) else { continue };
        let position = message.position;
        let Some(placed) = region.get_block(position.into(), 0).filter(|&block| ContainerKind::of(&blocks, block) == Some(kind)) else {
            continue;
        };
        let Some(facing) = facing_of(&blocks, placed) else { continue };
        let pair_at = |cell: IVec3| at.get(dimension, cell).and_then(|entity| pairs.get(entity).ok()).copied();
        let view = PairView {
            level: region,
            blocks: &blocks,
            pair_at: &pair_at,
        };
        let Some(neighbour) = view.partner_for(kind, position, &facing) else { continue };
        let (Some(lead), Some(follower)) = (at.get(dimension, neighbour), at.get(dimension, position)) else {
            continue;
        };
        commands.entity(lead).insert(ChestPair { lead: true, partner: position });
        commands.entity(follower).insert(ChestPair { lead: false, partner: neighbour });
    }
}

pub struct ContainerPlugin;

impl Plugin for ContainerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowBehaviors>()
            .add_message::<BlockContainerChanged>()
            .add_plugins((
                BlockEntityPlugin::<InventoryComponent, Container>::new(Container::load, Container::save),
                BlockEntityPlugin::<InventoryComponent, ChestPair>::new(ChestPair::load, ChestPair::save),
                BlockEntitySyncPlugin::<ChestPair>::default(),
                BlockEntityPlugin::<FurnaceComponent, StoredExperience>::new(StoredExperience::load, StoredExperience::save),
            ))
            .add_observer(drop_container_items)
            .add_observer(unpair_destroyed_chest)
            .add_systems(Players, (pair_placed_containers, block_window::refresh_container_windows).chain().in_set(BlockEditStage::Done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::block_entity_component::BlockEntityComponent;
    use crate::block::placement::{Elevation, Placer, orient};
    use crate::core::math::enums::block_face::BlockFace;
    use crate::inventory::window::WindowRefreshRequest;
    use crate::inventory::window::test_support::Harness;
    use crate::level::block_entity::stored_nbt;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_vanilla_data::window_kind;
    use std::sync::Arc;

    const LEAD: IVec3 = IVec3::new(4, 10, 4);
    const FOLLOWER: IVec3 = IVec3::new(5, 10, 4);
    const SPOT: IVec3 = IVec3::new(8, 10, 8);
    const DIMENSION: DimensionId = DimensionId(0);

    fn registries() -> BlockRegistry {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        blocks
    }

    fn base_tag(blocks: &BlockRegistry, block: BlockId, position: IVec3) -> nbtx::Compound {
        blocks.component::<BlockEntityComponent>(block).unwrap().base_tag(position.x, position.y, position.z)
    }

    fn placed(blocks: &BlockRegistry, name: &str, pitch: f32, yaw: f32) -> BlockId {
        let placer = Placer {
            position: IVec3::ZERO,
            clicked: BlockFace::Up,
            click_height: 0.0,
            yaw,
            pitch,
            elevation: Elevation::Level,
            sneaking: false,
        };
        orient(blocks, blocks.get_block_id(name).unwrap(), &placer, |_| None).unwrap()
    }

    fn chest_facing(yaw: f32) -> String {
        let blocks = registries();
        facing_of(&blocks, placed(&blocks, "minecraft:chest", 0.0, yaw)).unwrap()
    }

    fn barrel_facing(pitch: f32, yaw: f32) -> i32 {
        let blocks = registries();
        match blocks.get_permutation(placed(&blocks, "minecraft:barrel", pitch, yaw)).unwrap().get_state_value(FACING_DIRECTION) {
            Some(BlockState::Int(facing)) => *facing,
            _ => panic!("barrel has no facing"),
        }
    }

    fn kind_named(blocks: &BlockRegistry, name: &str) -> Option<ContainerKind> {
        ContainerKind::of(blocks, blocks.get_block_id(name).unwrap())
    }

    #[test]
    fn every_container_block_is_recognised() {
        let blocks = registries();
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
        let blocks = registries();
        let id = |name: &str| blocks.component::<BlockEntityComponent>(blocks.get_block_id(name).unwrap()).unwrap().id.to_string();
        assert_eq!(id("minecraft:chest"), "Chest");
        assert_eq!(id("minecraft:trapped_chest"), "Chest");
        assert_eq!(id("minecraft:barrel"), "Barrel");
        assert_eq!(id("minecraft:ender_chest"), "EnderChest");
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
        let blocks = registries();
        for name in ["minecraft:chest", "minecraft:trapped_chest", "minecraft:ender_chest"] {
            let block = blocks.get_block_id(name).unwrap();
            let kind = ContainerKind::of(&blocks, block).unwrap();
            for yaw in [0.0, 90.0, 180.0, 270.0] {
                let id = placed(&blocks, name, 0.0, yaw);
                assert_eq!(ContainerKind::of(&blocks, id), Some(kind));
                assert_eq!(facing_of(&blocks, id), Some(chest_facing(yaw)));
            }
        }
        let block = blocks.get_block_id("minecraft:barrel").unwrap();
        let barrel = placed(&blocks, "minecraft:barrel", 80.0, 0.0);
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

    fn paired_dimension(blocks: &BlockRegistry) -> Dimension {
        let mut level = crate::block_edit::tests::flat_dimension(blocks);
        let chest = placed(blocks, "minecraft:chest", 0.0, 0.0);
        for (position, pair) in [(LEAD, ChestPair { lead: true, partner: FOLLOWER }), (FOLLOWER, ChestPair { lead: false, partner: LEAD })] {
            assert!(level.set_block(position.into(), 0, chest));
            let mut tag = base_tag(blocks, chest, position);
            pair.save(&mut tag);
            crate::block_edit::tests::store_block_entity(&mut level, position, tag);
        }
        level
    }

    fn chest_harness(extra: impl FnOnce(&BlockRegistry, &mut Dimension)) -> Harness {
        let mut windows = WindowBehaviors::default();
        windows.register(window_kind::CHEST, Arc::new(ChestWindow));
        windows.register(window_kind::ENDER_CHEST, Arc::new(EnderChestWindow));
        let mut harness = Harness::new(
            |blocks| {
                let mut dimension = paired_dimension(blocks);
                extra(blocks, &mut dimension);
                dimension
            },
            windows,
        );
        harness.world.init_resource::<Messages<WindowRefreshRequest>>();
        harness.world.init_resource::<Messages<BlockContainerChanged>>();
        harness.world.init_resource::<Messages<BlockPlaced>>();
        harness
    }

    fn entity_at(harness: &Harness, position: IVec3) -> Entity {
        block_entity_at(&harness.world, DIMENSION, position).expect("a block entity")
    }

    fn container_at(harness: &Harness, position: IVec3) -> &Inventory {
        &harness.world.get::<Container>(entity_at(harness, position)).expect("a container").slots
    }

    fn fill(harness: &mut Harness, position: IVec3, slot: usize, stack: ItemStack) {
        let entity = entity_at(harness, position);
        harness.world.get_mut::<Container>(entity).unwrap().slots.set(slot, stack);
    }

    fn set_block(harness: &mut Harness, position: IVec3, block: BlockId) {
        assert!(levels::dimension_mut(&mut harness.world, DIMENSION).unwrap().set_block(position.into(), 0, block));
        crate::level::block_entity::reconcile_block_entities(&mut harness.world);
    }

    fn halves(harness: &Harness, position: IVec3) -> Option<(IVec3, Option<IVec3>)> {
        world_pair_view(&harness.world, DIMENSION, |view| view.halves(position)).flatten()
    }

    fn close_window_of(harness: &mut Harness, viewer: Entity) {
        let id = harness.open_window(viewer).unwrap().id.0 as u32;
        harness.world.write_message(crate::inventory::window::WindowCloseRequest { entity: viewer, window: id });
    }

    fn changed_containers(harness: &Harness) -> Vec<IVec3> {
        harness
            .world
            .resource::<Messages<BlockContainerChanged>>()
            .iter_current_update_messages()
            .map(|changed| changed.position)
            .collect()
    }

    #[test]
    fn chests_load_their_pairing_and_each_half_owns_its_own_slots() {
        let harness = chest_harness(|_, _| {});
        for (position, lead, partner) in [(LEAD, true, FOLLOWER), (FOLLOWER, false, LEAD)] {
            assert_eq!(harness.world.get::<ChestPair>(entity_at(&harness, position)), Some(&ChestPair { lead, partner }));
            assert_eq!(container_at(&harness, position).size(), CHEST_SIZE);
        }
    }

    #[test]
    fn a_pair_resolves_to_its_lead_and_follower_whichever_half_is_clicked() {
        let ender = |blocks: &BlockRegistry, level: &mut Dimension| {
            assert!(level.set_block(SPOT.into(), 0, blocks.get_block_id("minecraft:ender_chest").unwrap()));
        };
        let harness = chest_harness(ender);
        for clicked in [LEAD, FOLLOWER] {
            assert_eq!(halves(&harness, clicked), Some((LEAD, Some(FOLLOWER))));
        }
        assert_eq!(halves(&harness, SPOT), Some((SPOT, None)));
        assert!(block_entity_at(&harness.world, DIMENSION, SPOT).is_none_or(|entity| harness.world.get::<Container>(entity).is_none()));
    }

    #[test]
    fn a_saved_chest_keeps_its_items_pairing_and_unknown_keys() {
        let loot = |blocks: &BlockRegistry, level: &mut Dimension| {
            let chest = blocks.get_block_id("minecraft:chest").unwrap();
            assert!(level.set_block(SPOT.into(), 0, chest));
            let mut tag = base_tag(blocks, chest, SPOT);
            tag.insert("LootTable".into(), nbtx::Value::String("minecraft:chests/igloo_chest".into()));
            tag.insert("LootTableSeed".into(), nbtx::Value::Int(42));
            crate::block_edit::tests::store_block_entity(level, SPOT, tag);
        };
        let mut harness = chest_harness(loot);
        let apple = harness.stack("minecraft:apple", 12);
        fill(&mut harness, LEAD, 3, apple.clone());

        let lead = entity_at(&harness, LEAD);
        let saved = stored_nbt(&mut harness.world, lead).expect("the chest saves");
        assert_eq!(saved.get("pairlead".as_bytes()), Some(&nbtx::Value::Byte(1)));
        assert_eq!(saved.get("pairx".as_bytes()), Some(&nbtx::Value::Int(FOLLOWER.x)));
        assert_eq!(saved.get("pairz".as_bytes()), Some(&nbtx::Value::Int(FOLLOWER.z)));

        let looted = entity_at(&harness, SPOT);
        let kept = stored_nbt(&mut harness.world, looted).expect("the chest saves");
        assert_eq!(kept.get("LootTable".as_bytes()), Some(&nbtx::Value::String("minecraft:chests/igloo_chest".into())));
        assert_eq!(kept.get("LootTableSeed".as_bytes()), Some(&nbtx::Value::Int(42)));

        let reloaded = chest_harness(|_, level| {
            crate::block_edit::tests::store_block_entity(level, LEAD, saved);
        });
        assert_eq!(container_at(&reloaded, LEAD).get(3).map(|stack| (stack.id, stack.count)), Some((apple.id, apple.count)));
        assert_eq!(halves(&reloaded, FOLLOWER), Some((LEAD, Some(FOLLOWER))));
    }

    #[test]
    fn items_in_missing_slots_or_unknown_items_are_skipped() {
        let harness = chest_harness(|blocks, level| {
            let mut tag = base_tag(blocks, level.get_block(LEAD.into(), 0).unwrap(), LEAD);
            let mut entry = nbtx::Compound::new();
            entry.insert("Slot".into(), nbtx::Value::Byte(90));
            entry.insert("Name".into(), nbtx::Value::String("minecraft:apple".into()));
            entry.insert("Count".into(), nbtx::Value::Byte(1));
            let mut unknown = nbtx::Compound::new();
            unknown.insert("Slot".into(), nbtx::Value::Byte(0));
            unknown.insert("Name".into(), nbtx::Value::String("minecraft:not_an_item".into()));
            unknown.insert("Count".into(), nbtx::Value::Byte(1));
            tag.insert("Items".into(), nbtx::Value::List(nbtx::ValueList::Compound(vec![entry, unknown])));
            crate::block_edit::tests::store_block_entity(level, LEAD, tag);
        });
        assert!(container_at(&harness, LEAD).slots().iter().all(ItemStack::is_empty));
    }

    #[test]
    fn breaking_a_chest_drops_its_items_and_unpairs_the_other_half() {
        let mut harness = chest_harness(|_, _| {});
        let apple = harness.stack("minecraft:apple", 5);
        fill(&mut harness, FOLLOWER, 0, apple.clone());
        let air = harness.world.resource::<BlockRegistry>().air();
        set_block(&mut harness, FOLLOWER, air);

        let mut dropped = harness.world.query::<&ItemEntity>();
        let drops: Vec<(i16, u16)> = dropped.iter(&harness.world).map(|item| (item.stack().id, item.stack().count)).collect();
        assert_eq!(drops, vec![(apple.id, apple.count)]);
        assert!(harness.world.get::<ChestPair>(entity_at(&harness, LEAD)).is_none());
        assert_eq!(halves(&harness, LEAD), Some((LEAD, None)));
    }

    #[test]
    fn placing_a_chest_beside_a_lone_one_pairs_them() {
        let mut harness = chest_harness(|_, _| {});
        let chest = levels::dimension(&harness.world, DIMENSION).unwrap().get_block(FOLLOWER.into(), 0).unwrap();
        let air = harness.world.resource::<BlockRegistry>().air();
        set_block(&mut harness, FOLLOWER, air);
        set_block(&mut harness, FOLLOWER, chest);
        let player = harness.viewer_near(FOLLOWER);
        harness.world.write_message(BlockPlaced {
            entity: player,
            position: FOLLOWER,
            block_id: chest,
            face: 1,
            consumed_slot: None,
            item: ItemStack::air(),
        });
        harness.world.run_system_once(pair_placed_containers).unwrap();
        harness.world.flush();

        for clicked in [LEAD, FOLLOWER] {
            assert_eq!(halves(&harness, clicked), Some((LEAD, Some(FOLLOWER))));
        }
    }

    #[test]
    fn opening_a_double_chest_lifts_both_lids_once_and_the_last_viewer_lowers_them() {
        let mut harness = chest_harness(|_, _| {});
        let (first, second) = (harness.viewer_near(LEAD), harness.viewer_near(FOLLOWER));
        let opened: Vec<Entity> = [(first, LEAD), (second, FOLLOWER)]
            .into_iter()
            .map(|(viewer, clicked)| harness.open(viewer, clicked).expect("opens"))
            .collect();
        let (lead, follower) = (entity_at(&harness, LEAD), entity_at(&harness, FOLLOWER));
        for window in &opened {
            assert_eq!(harness.world.get::<BlockWindow>(*window), Some(&BlockWindow(BlockEntityKey::new(DIMENSION, LEAD))));
            let containers = harness.world.get::<WindowContainers>(*window).unwrap();
            assert_eq!((containers.lead, containers.follower), (lead, Some(follower)));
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
    fn a_double_chest_window_joins_and_splits_the_two_halves_and_reports_both_changed() {
        let mut harness = chest_harness(|_, _| {});
        let viewer = harness.viewer_near(LEAD);
        let window = harness.open(viewer, FOLLOWER).expect("opens");
        let apple = harness.stack("minecraft:apple", 3);
        let stone = harness.stack("minecraft:stone", 5);
        fill(&mut harness, LEAD, 2, apple.clone());
        fill(&mut harness, FOLLOWER, 4, stone.clone());

        let joined = ChestWindow.inventory(&harness.world, window).unwrap();
        assert_eq!(joined.size(), DOUBLE_CHEST_SIZE);
        assert_eq!(joined.get(2).unwrap().id, apple.id);
        assert_eq!(joined.get(CHEST_SIZE + 4).unwrap().id, stone.id);

        let mut edited = joined;
        edited.set(0, harness.stack("minecraft:dirt", 1));
        edited.set(CHEST_SIZE + 4, harness.stack("minecraft:coal", 2));
        ChestWindow.commit(&mut harness.world, window, edited);
        assert_eq!(container_at(&harness, LEAD).get(0).unwrap().count, 1);
        assert_eq!(container_at(&harness, FOLLOWER).get(4).unwrap().count, 2);
        assert_eq!(changed_containers(&harness), vec![LEAD, FOLLOWER]);
    }

    #[test]
    fn an_edit_of_either_half_refreshes_the_other_viewers_but_not_the_editor() {
        let mut harness = chest_harness(|_, _| {});
        let (first, second) = (harness.viewer_near(LEAD), harness.viewer_near(FOLLOWER));
        let window = harness.open(first, LEAD).unwrap();
        harness.open(second, FOLLOWER).unwrap();
        let mut edited = ChestWindow.inventory(&harness.world, window).unwrap();
        edited.set(CHEST_SIZE + 1, harness.stack("minecraft:apple", 1));
        ChestWindow.commit(&mut harness.world, window, edited);
        harness.world.run_system_once(block_window::refresh_container_windows).unwrap();
        let refreshed: Vec<(Entity, bool)> = harness
            .world
            .resource::<Messages<WindowRefreshRequest>>()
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
        assert!(levels::dimension_mut(&mut harness.world, DIMENSION).unwrap().set_block(FOLLOWER.into(), 0, air));
        harness.update();
        let closed = harness.closed();
        assert_eq!(closed.len(), 2);
        assert!(closed.iter().all(|closed| closed.cause == crate::inventory::window::WindowCloseCause::Unreachable));
        harness.cleanup();
        assert!(harness.window_of(first).is_none() && harness.window_of(second).is_none());
    }

    #[test]
    fn an_ender_chest_shows_each_viewer_its_own_inventory_and_never_reports_a_block_change() {
        let ender = |blocks: &BlockRegistry, level: &mut Dimension| {
            assert!(level.set_block(SPOT.into(), 0, blocks.get_block_id("minecraft:ender_chest").unwrap()));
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
        assert!(changed_containers(&harness).is_empty());
    }

    #[test]
    fn barrels_swap_their_open_bit_and_play_their_sounds() {
        let blocks = registries();
        let closed = placed(&blocks, "minecraft:barrel", 0.0, 0.0);
        let mut harness = chest_harness(|_, level| {
            assert!(level.set_block(SPOT.into(), 0, closed));
        });
        let viewer = harness.viewer_near(SPOT);
        harness.open(viewer, SPOT).expect("opens");
        let opened = levels::dimension(&harness.world, DIMENSION).and_then(|dimension| dimension.get_block(SPOT.into(), 0)).unwrap();
        assert_ne!(opened, closed);
        close_window_of(&mut harness, viewer);
        harness.tick();
        assert_eq!(levels::dimension(&harness.world, DIMENSION).and_then(|dimension| dimension.get_block(SPOT.into(), 0)).unwrap(), closed);
        let sounds: Vec<String> = harness
            .world
            .resource::<Messages<crate::level::LevelSoundRequest>>()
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
            .resource::<Messages<crate::level::LevelSoundRequest>>()
            .iter_current_update_messages()
            .map(|sound| sound.name.to_string())
            .collect();
        assert_eq!(sounds, vec!["chest.open", "chest.closed"]);
    }
}
