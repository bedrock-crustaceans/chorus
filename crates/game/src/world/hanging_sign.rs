use crate::block::BlockId;
use crate::block::component::support_component::SupportFace;
use crate::block::state::block_state::BlockState;
use crate::block::state::common::{ATTACHED_BIT, FACING_DIRECTION, GROUND_SIGN_DIRECTION, HANGING};
use crate::block::support;
use crate::block_edit::is_replaceable;
use crate::core::math::enums::block_face::BlockFace;
use crate::registry::block_registry::BlockRegistry;
use glam::IVec3;

const HANGING_SIGN_SUFFIX: &str = "hanging_sign";
const VIEW_PRECISION: f32 = 1000.0;
const ROTATION_STEPS: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
pub struct Looking {
    pub yaw: f32,
    pub pitch: f32,
    pub sneaking: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Vertical,
    North,
    East,
}

fn axis(face: BlockFace) -> Axis {
    match face {
        BlockFace::Down | BlockFace::Up => Axis::Vertical,
        BlockFace::North | BlockFace::South => Axis::North,
        BlockFace::West | BlockFace::East => Axis::East,
    }
}

fn axis_of_rotation(rotation: i32) -> Option<Axis> {
    match rotation.rem_euclid(8) {
        0 => Some(Axis::North),
        4 => Some(Axis::East),
        _ => None,
    }
}

fn facing_of_yaw(yaw: f32) -> BlockFace {
    match ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) {
        0 => BlockFace::South,
        1 => BlockFace::West,
        2 => BlockFace::North,
        _ => BlockFace::East,
    }
}

fn standing_rotation(yaw: f32) -> i32 {
    ((yaw + 180.0) * ROTATION_STEPS / 360.0 + 0.5).floor() as i32 & 15
}

fn truncated(value: f32) -> f32 {
    (value * VIEW_PRECISION).trunc() / VIEW_PRECISION
}

fn view_order(pitch: f32, yaw: f32) -> [BlockFace; 6] {
    let pitch = pitch.to_radians();
    let turn = (-yaw).to_radians();
    let (sin_pitch, cos_pitch) = (truncated(pitch.sin()), truncated(pitch.cos()));
    let (sin_turn, cos_turn) = (truncated(turn.sin()), truncated(turn.cos()));
    let vertical = if sin_pitch < 0.0 { BlockFace::Up } else { BlockFace::Down };
    let east_west = if sin_turn > 0.0 { BlockFace::East } else { BlockFace::West };
    let north_south = if cos_turn > 0.0 { BlockFace::South } else { BlockFace::North };
    let (x_weight, z_weight, y_weight) = (sin_turn.abs() * cos_pitch, cos_turn.abs() * cos_pitch, sin_pitch.abs());
    let (first, second, first_weight, second_weight) = if sin_turn.abs() <= cos_turn.abs() {
        (north_south, east_west, z_weight, x_weight)
    } else {
        (east_west, north_south, x_weight, z_weight)
    };
    let [a, b, c] = if first_weight < y_weight {
        [vertical, first, second]
    } else if y_weight < second_weight {
        [first, second, vertical]
    } else {
        [first, vertical, second]
    };
    [a, b, c, c.get_opposite(), b.get_opposite(), a.get_opposite()]
}

fn prioritized(pitch: f32, yaw: f32, clicked: BlockFace, keep_order: bool) -> Vec<BlockFace> {
    let mut order = view_order(pitch, yaw).to_vec();
    if !keep_order {
        let opposite = clicked.get_opposite();
        order.retain(|face| *face != opposite);
        order.insert(0, opposite);
    }
    order
}

pub fn is_hanging_sign(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.get_permutation(block).is_some_and(|permutation| permutation.get_identifier().ends_with(HANGING_SIGN_SUFFIX))
}

fn int_state(registry: &BlockRegistry, block: BlockId, name: &str) -> Option<i32> {
    match registry.get_permutation(block)?.get_state_value(name) {
        Some(BlockState::Int(value)) => Some(*value),
        _ => None,
    }
}

fn bool_state(registry: &BlockRegistry, block: BlockId, name: &str) -> bool {
    matches!(registry.get_permutation(block).and_then(|permutation| permutation.get_state_value(name)), Some(BlockState::Bool(true)))
}

fn with_states(registry: &BlockRegistry, block: BlockId, states: &[(&str, BlockState)]) -> Option<BlockId> {
    let identifier = registry.get_permutation(block)?.get_identifier();
    registry.get_block_id_with_states(identifier, states)
}

fn may_place(registry: &BlockRegistry, candidate: BlockId, position: IVec3, block_at: &dyn Fn(IVec3) -> Option<BlockId>) -> bool {
    let free = block_at(position).is_some_and(|existing| existing == registry.air() || is_replaceable(registry, existing));
    free && support::is_supported(registry, candidate, position, block_at)
}

fn ceiling(registry: &BlockRegistry, block: BlockId, position: IVec3, looking: Looking, block_at: &dyn Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let above = block_at(position + IVec3::Y).unwrap_or(registry.air());
    let facing = facing_of_yaw(looking.yaw);
    let rotation = standing_rotation(looking.yaw);
    let supports = support::holds_need(registry, above, BlockFace::Down, SupportFace::Inner);
    let fully_supports = support::holds_need(registry, above, BlockFace::Down, SupportFace::All);
    let along_chains = is_hanging_sign(registry, above) && {
        let attached = bool_state(registry, above, ATTACHED_BIT.identifier());
        if bool_state(registry, above, HANGING.identifier()) && attached {
            let above_axis = int_state(registry, above, GROUND_SIGN_DIRECTION.identifier()).and_then(axis_of_rotation);
            above_axis.is_some() && above_axis == axis_of_rotation(rotation)
        } else {
            int_state(registry, above, FACING_DIRECTION.identifier())
                .and_then(|direction| BlockFace::from_index(direction as usize).ok())
                .map(axis)
                == Some(axis(facing))
        }
    };
    let straight = if looking.sneaking { !supports } else { along_chains || !supports || fully_supports };
    let states: Vec<(&str, BlockState)> = if straight {
        vec![
            (FACING_DIRECTION.identifier(), BlockState::Int(facing.get_index() as i32)),
            (HANGING.identifier(), BlockState::Bool(true)),
        ]
    } else {
        vec![
            (GROUND_SIGN_DIRECTION.identifier(), BlockState::Int(rotation)),
            (HANGING.identifier(), BlockState::Bool(true)),
            (ATTACHED_BIT.identifier(), BlockState::Bool(true)),
        ]
    };
    with_states(registry, block, &states).filter(|candidate| may_place(registry, *candidate, position, block_at))
}

fn wall(registry: &BlockRegistry, block: BlockId, position: IVec3, face: BlockFace, looking: Looking, block_at: &dyn Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let keep_order = block_at(position).is_some_and(|existing| existing != registry.air() && is_replaceable(registry, existing));
    prioritized(looking.pitch, looking.yaw, face, keep_order)
        .into_iter()
        .filter(|direction| direction.is_horizontal() && axis(*direction) != axis(face))
        .find_map(|direction| {
            let facing = direction.get_opposite();
            with_states(
                registry,
                block,
                &[
                    (FACING_DIRECTION.identifier(), BlockState::Int(facing.get_index() as i32)),
                    (HANGING.identifier(), BlockState::Bool(false)),
                ],
            )
            .filter(|candidate| may_place(registry, *candidate, position, block_at))
        })
}

pub fn block_to_place(registry: &BlockRegistry, block: BlockId, position: IVec3, face: BlockFace, looking: Looking, block_at: &dyn Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    if face == BlockFace::Down {
        ceiling(registry, block, position, looking, block_at)
    } else {
        wall(registry, block, position, face, looking, block_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        registry
    }

    fn id(registry: &BlockRegistry, name: &str) -> BlockId {
        registry.get_block_id(name).unwrap()
    }

    fn states(registry: &BlockRegistry, block: BlockId) -> (Option<i32>, Option<i32>, bool, bool) {
        (
            int_state(registry, block, FACING_DIRECTION.identifier()),
            int_state(registry, block, GROUND_SIGN_DIRECTION.identifier()),
            bool_state(registry, block, HANGING.identifier()),
            bool_state(registry, block, ATTACHED_BIT.identifier()),
        )
    }

    fn world(registry: &BlockRegistry, cells: &[(IVec3, &str)]) -> impl Fn(IVec3) -> Option<BlockId> + use<> {
        let cells: Vec<(IVec3, BlockId)> = cells.iter().map(|(position, name)| (*position, id(registry, name))).collect();
        let air = registry.air();
        move |position| Some(cells.iter().find(|(cell, _)| *cell == position).map_or(air, |(_, block)| *block))
    }

    #[test]
    fn the_view_order_puts_the_dominant_direction_first_and_ends_with_the_opposites() {
        assert_eq!(view_order(0.0, 0.0)[..3], [BlockFace::South, BlockFace::Down, BlockFace::West]);
        assert_eq!(view_order(0.0, 90.0)[0], BlockFace::West);
        assert_eq!(view_order(-80.0, 0.0)[0], BlockFace::Up);
        assert_eq!(view_order(60.0, 180.0)[0], BlockFace::Down);
        assert_eq!(view_order(0.0, 0.0)[3..], [BlockFace::East, BlockFace::Up, BlockFace::North]);
    }

    #[test]
    fn a_wall_hanging_sign_faces_away_from_the_wall_and_the_top_face_has_no_ceiling() {
        let registry = registry();
        let item = id(&registry, "minecraft:oak_hanging_sign");
        let wall_cell = IVec3::new(0, 4, 0);
        let looking = Looking {
            yaw: 180.0,
            pitch: 0.0,
            sneaking: false,
        };
        let block_at = world(&registry, &[(IVec3::new(0, 4, -1), "minecraft:stone")]);
        let placed = block_to_place(&registry, item, wall_cell, BlockFace::South, looking, &block_at).expect("a wall hanging sign");
        let (facing, _, hanging, _) = states(&registry, placed);
        assert!(!hanging);
        let facing = BlockFace::from_index(facing.unwrap() as usize).unwrap();
        assert!(matches!(facing, BlockFace::West | BlockFace::East));
        let blocked = world(&registry, &[(wall_cell, "minecraft:stone")]);
        assert!(block_to_place(&registry, item, wall_cell, BlockFace::South, looking, &blocked).is_none());
    }

    #[test]
    fn a_ceiling_hanging_sign_hangs_straight_unless_sneaking_under_a_supporting_block() {
        let registry = registry();
        let item = id(&registry, "minecraft:oak_hanging_sign");
        let cell = IVec3::new(0, 4, 0);
        let block_at = world(&registry, &[(IVec3::new(0, 5, 0), "minecraft:stone")]);
        let looking = |sneaking| Looking { yaw: 90.0, pitch: 0.0, sneaking };
        let straight = block_to_place(&registry, item, cell, BlockFace::Down, looking(false), &block_at).expect("a hanging sign");
        let (facing, _, hanging, attached_bit) = states(&registry, straight);
        assert_eq!((facing, hanging, attached_bit), (Some(BlockFace::West.get_index() as i32), true, false));
        let attached = block_to_place(&registry, item, cell, BlockFace::Down, looking(true), &block_at).expect("an attached hanging sign");
        let (_, rotation, hanging, attached_bit) = states(&registry, attached);
        assert_eq!((rotation, hanging, attached_bit), (Some(standing_rotation(90.0)), true, true));
        let nothing_above = world(&registry, &[]);
        assert!(block_to_place(&registry, item, cell, BlockFace::Down, looking(false), &nothing_above).is_none());
    }
}
