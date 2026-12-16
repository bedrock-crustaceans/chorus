use crate::block::BlockId;
use crate::block::component::bed_component::BedComponent;
use crate::block::state::block_state::BlockState;
use crate::block_edit::placement_free;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::{IVec3, Vec3};

pub const NOT_VALID: &str = "tile.bed.notValid";

pub fn is_bed(registry: &BlockRegistry, block_id: BlockId) -> bool {
    BedState::read(registry, block_id).is_some()
}

pub fn direction_from_yaw(yaw: f32) -> i32 {
    ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4)
}

pub fn placeable_block(stack: &ItemStack, registry: &BlockRegistry, items: &ItemRegistry) -> Option<BlockId> {
    if stack.block_runtime_id != 0 {
        return Some(BlockId(stack.block_runtime_id));
    }
    items.identifier(stack.id).and_then(|identifier| registry.block_for_item(identifier))
}

pub fn bed_placeable(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, foot: IVec3, yaw: f32) -> bool {
    let (_, head) = placed_halves(foot, yaw);
    [foot, head]
        .into_iter()
        .all(|half| placement_free(level, registry, dimension, half) && is_support(level, registry, dimension, half - IVec3::Y))
}

pub fn bed_spawn_feet(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<Vec3> {
    let block = level.get_block(dimension, position.into(), 0)?;
    let (foot, head) = BedState::read(registry, block)?.halves(position);
    let standable = |cell: IVec3| is_passable(level, registry, dimension, cell) && is_passable(level, registry, dimension, cell + IVec3::Y) && is_support(level, registry, dimension, cell - IVec3::Y);
    let beside = [head, foot]
        .into_iter()
        .flat_map(|half| BED_SIDES.map(|side| half + side))
        .find(|cell| *cell != foot && *cell != head && standable(*cell));
    let cell = beside.or_else(|| {
        let top = head + IVec3::Y;
        (is_passable(level, registry, dimension, top) && is_passable(level, registry, dimension, top + IVec3::Y)).then_some(top)
    })?;
    Some(cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5))
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
}

const BED_SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedState {
    pub direction: i32,
    pub head: bool,
    pub occupied: bool,
}

impl BedState {
    pub fn read(registry: &BlockRegistry, block_id: BlockId) -> Option<Self> {
        let permutation = registry.get_permutation(block_id)?;
        registry.component::<BedComponent>(block_id)?;
        let BlockState::Int(direction) = permutation.get_state_value("direction")? else {
            return None;
        };
        let flag = |name: &str| matches!(permutation.get_state_value(name), Some(BlockState::Bool(true)));
        Some(Self {
            direction: *direction,
            head: flag("head_piece_bit"),
            occupied: flag("occupied_bit"),
        })
    }

    pub fn block_id(&self, registry: &BlockRegistry, bed: BlockId) -> Option<BlockId> {
        registry.get_block_id_with_states(
            registry.get_permutation(bed)?.get_identifier(),
            &[
                ("direction", BlockState::Int(self.direction)),
                ("head_piece_bit", BlockState::Bool(self.head)),
                ("occupied_bit", BlockState::Bool(self.occupied)),
            ],
        )
    }

    pub fn halves(&self, position: IVec3) -> (IVec3, IVec3) {
        let offset = head_offset(self.direction);
        if self.head { (position - offset, position) } else { (position, position + offset) }
    }
}

pub fn placed_halves(foot: IVec3, yaw: f32) -> (i32, IVec3) {
    let direction = direction_from_yaw(yaw);
    (direction, foot + head_offset(direction))
}

pub fn is_passable(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    placement_free(level, registry, dimension, position)
}

fn is_support(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    level.get_block(dimension, position.into(), 0).is_some() && !is_passable(level, registry, dimension, position)
}

pub fn head_offset(direction: i32) -> IVec3 {
    match direction.rem_euclid(4) {
        0 => IVec3::Z,
        1 => IVec3::NEG_X,
        2 => IVec3::NEG_Z,
        _ => IVec3::X,
    }
}
