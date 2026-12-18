use crate::block::BlockId;
use crate::block::component::bed_component::BedComponent;
use crate::block::state::block_state::BlockState;
use crate::block_edit::placement_free;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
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
    stand_up_cell(level, registry, dimension, position, None).map(|cell| cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5))
}

pub fn stand_up_cell(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, entered_from: Option<Vec3>) -> Option<IVec3> {
    let block = level.get_block(dimension, position.into(), 0)?;
    let state = BedState::read(registry, block)?;
    let (_, head) = state.halves(position);
    let direction = state.direction.rem_euclid(4);
    let left = entered_from.is_some_and(|entered| {
        let (entered, centre) = if direction % 2 == 0 { (entered.x, head.x as f32 + 0.5) } else { (entered.z, head.z as f32 + 0.5) };
        if direction < 2 { entered > centre } else { entered < centre }
    });
    let turns = STAND_UP_TURNS[direction as usize];
    STAND_UP_OFFSETS
        .into_iter()
        .map(|offset| if left { IVec3::new(-offset.x, offset.y, offset.z) } else { offset })
        .map(|offset| head + (0..turns).fold(offset, |offset, _| IVec3::new(-offset.z, offset.y, offset.x)))
        .find(|cell| can_stand_up(level, registry, dimension, *cell))
}

fn can_stand_up(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, cell: IVec3) -> bool {
    is_passable(level, registry, dimension, cell) && is_passable(level, registry, dimension, cell + IVec3::Y) && is_support(level, registry, dimension, cell - IVec3::Y)
}

const STAND_UP_TURNS: [i32; 4] = [2, 3, 0, 1];

const STAND_UP_OFFSETS: [IVec3; 12] = [
    IVec3::new(1, 0, 0),
    IVec3::new(1, 0, 1),
    IVec3::new(1, 0, 2),
    IVec3::new(0, 0, 2),
    IVec3::new(-1, 0, 2),
    IVec3::new(-1, 0, 1),
    IVec3::new(-1, 0, 0),
    IVec3::new(-1, 0, -1),
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, -1),
    IVec3::new(0, 1, 0),
    IVec3::new(0, 1, 1),
];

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
