use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::shape_component::{CORNER_INNER_LEFT, CORNER_INNER_RIGHT, CORNER_NONE, CORNER_OUTER_LEFT, CORNER_OUTER_RIGHT, NOT_JOINABLE, ShapeComponent, ShapeRule};
use crate::state::block_state::BlockState;
use crate::support;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub fn derives_shape(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.component::<ShapeComponent>(block).is_some_and(ShapeComponent::derives_state)
}

pub fn resolve(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> BlockId {
    let Some(component) = registry.component::<ShapeComponent>(block) else {
        return block;
    };
    let updates = match component.rule {
        ShapeRule::Passive => return block,
        ShapeRule::Joins { sides, joins, full_faces } => sides
            .iter()
            .map(|(face, state)| {
                let joined = block_at(face.step(position)).is_some_and(|neighbour| joins_across(registry, neighbour, *face, joins, full_faces));
                (*state, BlockState::Bool(joined))
            })
            .collect::<Vec<_>>(),
        ShapeRule::Corners { facing, flipped, corner } => {
            let Some(permutation) = registry.get_permutation(block) else {
                return block;
            };
            let Some(front) = facing.facing(permutation) else {
                return block;
            };
            let shape = corner_shape(registry, block, position, front, flipped, corner, &block_at);
            vec![(corner, BlockState::from(shape))]
        }
    };
    with_states(registry, block, &updates).unwrap_or(block)
}

fn joins_across(registry: &BlockRegistry, neighbour: BlockId, face: BlockFace, joins: &[&str], full_faces: bool) -> bool {
    let toward_me = face.get_opposite();
    if let Some(shape) = registry.component::<ShapeComponent>(neighbour) {
        if shape.family == NOT_JOINABLE {
            return false;
        }
        if joins.contains(&shape.family) && open_toward(registry, neighbour, shape, toward_me) {
            return true;
        }
    }
    full_faces && support::is_solid_full_cube(registry, neighbour)
}

fn open_toward(registry: &BlockRegistry, neighbour: BlockId, shape: &ShapeComponent, face: BlockFace) -> bool {
    let Some(open_sides) = shape.open_sides else {
        return true;
    };
    registry
        .get_permutation(neighbour)
        .and_then(|permutation| open_sides.facing(permutation))
        .is_none_or(|facing| facing.get_axis() != face.get_axis())
}

fn corner_shape(registry: &BlockRegistry, block: BlockId, position: IVec3, front: BlockFace, flipped: &str, corner: &str, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> &'static str {
    let left = front.rotate_y_ccw();
    let right = left.get_opposite();
    let me = registry.get_permutation(block);
    let flip = me.and_then(|permutation| permutation.get_state_value(flipped));
    let facing_of = |neighbour: BlockId| -> Option<BlockFace> {
        let shape = registry.component::<ShapeComponent>(neighbour)?;
        let ShapeRule::Corners {
            facing, flipped: neighbour_flipped, ..
        } = shape.rule
        else {
            return None;
        };
        let permutation = registry.get_permutation(neighbour)?;
        if permutation.get_state_value(neighbour_flipped) != flip {
            return None;
        }
        facing.facing(permutation)
    };
    let differs = |at: IVec3| !block_at(at).is_some_and(|other| same_apart_from(registry, block, other, corner));

    if let Some(ahead) = block_at(front.step(position)).and_then(facing_of) {
        if ahead == left && differs(right.step(position)) {
            return CORNER_OUTER_LEFT;
        }
        if ahead == right && differs(left.step(position)) {
            return CORNER_OUTER_RIGHT;
        }
    }
    if let Some(behind) = block_at(front.get_opposite().step(position)).and_then(facing_of) {
        if behind == left && differs(left.step(position)) {
            return CORNER_INNER_LEFT;
        }
        if behind == right && differs(right.step(position)) {
            return CORNER_INNER_RIGHT;
        }
    }
    CORNER_NONE
}

fn same_apart_from(registry: &BlockRegistry, a: BlockId, b: BlockId, ignored: &str) -> bool {
    let (Some(a), Some(b)) = (registry.get_permutation(a), registry.get_permutation(b)) else {
        return false;
    };
    a.get_identifier() == b.get_identifier() && a.get_states().iter().all(|(name, value)| name.as_ref() == ignored || b.get_state_value(name) == Some(value))
}

fn with_states(registry: &BlockRegistry, block: BlockId, updates: &[(&str, BlockState)]) -> Option<BlockId> {
    let permutation = registry.get_permutation(block)?;
    let mut states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (name.as_ref(), value.clone())).collect();
    for (name, value) in updates {
        if let Some(slot) = states.iter_mut().find(|(existing, _)| existing == name) {
            slot.1 = value.clone();
        }
    }
    registry.get_block_id_with_states(permutation.get_identifier(), &states)
}
