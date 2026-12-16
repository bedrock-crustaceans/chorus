use crate::block::BlockId;
use crate::block::component::door_component::DoorComponent;
use crate::block::component::obstacle_component::ObstacleComponent;
use crate::block::component::solid_component::SolidComponent;
use crate::block::state::block_state::{BlockState, BlockStateDefinition};
use crate::block::state::common::{CARDINAL_DIRECTIONS, DOOR_HINGE_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT, UPPER_BLOCK_BIT};
use crate::block_edit::placement_free;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use crate::world::bed::direction_from_yaw;
use glam::IVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorState {
    pub direction: i32,
    pub upper: bool,
    pub hinge: bool,
    pub open: bool,
}

impl DoorState {
    pub fn read(registry: &BlockRegistry, block: BlockId) -> Option<Self> {
        registry.component::<DoorComponent>(block)?;
        let permutation = registry.get_permutation(block)?;
        let BlockState::Enum(facing) = permutation.get_state_value(MINECRAFT_CARDINAL_DIRECTION.identifier())? else {
            return None;
        };
        let flag = |state: &BlockStateDefinition| matches!(permutation.get_state_value(state.identifier()), Some(BlockState::Bool(true)));
        Some(Self {
            direction: CARDINAL_DIRECTIONS.iter().position(|name| *name == facing.as_ref())? as i32,
            upper: flag(&UPPER_BLOCK_BIT),
            hinge: flag(&DOOR_HINGE_BIT),
            open: flag(&OPEN_BIT),
        })
    }

    pub fn block_id(&self, registry: &BlockRegistry, door: BlockId) -> Option<BlockId> {
        registry.get_block_id_with_states(
            registry.get_permutation(door)?.get_identifier(),
            &[
                (
                    MINECRAFT_CARDINAL_DIRECTION.identifier(),
                    BlockState::Enum(CARDINAL_DIRECTIONS[self.direction.rem_euclid(4) as usize].into()),
                ),
                (UPPER_BLOCK_BIT.identifier(), BlockState::Bool(self.upper)),
                (DOOR_HINGE_BIT.identifier(), BlockState::Bool(self.hinge)),
                (OPEN_BIT.identifier(), BlockState::Bool(self.open)),
            ],
        )
    }
}

pub fn is_door(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.component::<DoorComponent>(block).is_some()
}

pub fn placed_direction(yaw: f32) -> i32 {
    (direction_from_yaw(yaw) + 1).rem_euclid(4)
}

pub fn direction_step(direction: i32) -> IVec3 {
    match direction.rem_euclid(4) {
        0 => IVec3::Z,
        1 => IVec3::NEG_X,
        2 => IVec3::NEG_Z,
        _ => IVec3::X,
    }
}

fn door_at(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    level.get_block(dimension, position.into(), 0).is_some_and(|block| is_door(registry, block))
}

fn blocks_solidly(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    level.get_block(dimension, position.into(), 0).is_some_and(|block| {
        registry.component::<ObstacleComponent>(block).copied().unwrap_or_default() == ObstacleComponent::FULL && registry.component::<SolidComponent>(block).is_none_or(|component| component.solid)
    })
}

fn door_in_column(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    door_at(level, registry, dimension, position) || door_at(level, registry, dimension, position + IVec3::Y)
}

fn solid_in_column(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> usize {
    usize::from(blocks_solidly(level, registry, dimension, position)) + usize::from(blocks_solidly(level, registry, dimension, position + IVec3::Y))
}

pub fn hinge_for(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, direction: i32) -> bool {
    let step = direction_step(direction);
    let (left, right) = (position - step, position + step);
    let door_left = door_in_column(level, registry, dimension, left);
    let door_right = door_in_column(level, registry, dimension, right);
    if door_left && !door_right {
        return true;
    }
    solid_in_column(level, registry, dimension, left) < solid_in_column(level, registry, dimension, right)
}

pub fn door_placeable(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    let Some(definition) = level.dimension(dimension).map(|dimension| dimension.definition()) else {
        return false;
    };
    position.y < definition.min_y + definition.height - 1 && placement_free(level, registry, dimension, position) && placement_free(level, registry, dimension, position + IVec3::Y)
}
