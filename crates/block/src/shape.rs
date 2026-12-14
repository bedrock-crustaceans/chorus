use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::connection_component::ConnectionComponent;
use crate::component::connection_rule_component::ConnectionRuleComponent;
use crate::component::stair_corner_component::{CORNER_INNER_LEFT, CORNER_INNER_RIGHT, CORNER_NONE, CORNER_OUTER_LEFT, CORNER_OUTER_RIGHT, StairCornerComponent};
use crate::state::block_state::BlockState;
use crate::wall;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

const CONNECTION_STATES: [(BlockFace, &str); 4] = [
    (BlockFace::North, "minecraft:connection_north"),
    (BlockFace::East, "minecraft:connection_east"),
    (BlockFace::South, "minecraft:connection_south"),
    (BlockFace::West, "minecraft:connection_west"),
];

pub fn derives_shape(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.component::<StairCornerComponent>(block).is_some() || derived_connection(registry, block).is_some() || wall::derives_walls(registry, block)
}

fn derived_connection(registry: &BlockRegistry, block: BlockId) -> Option<&ConnectionComponent> {
    let connection = registry.component::<ConnectionComponent>(block)?;
    let permutation = registry.get_permutation(block)?;
    permutation.get_state_value(CONNECTION_STATES[0].1).map(|_| connection)
}

pub fn resolve(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> BlockId {
    if let Some(component) = registry.component::<StairCornerComponent>(block) {
        return resolve_corner(registry, block, position, component, &block_at);
    }
    if wall::derives_walls(registry, block) {
        return wall::resolve(registry, block, position, &block_at);
    }
    let Some(connection) = derived_connection(registry, block) else {
        return block;
    };
    let updates = CONNECTION_STATES
        .iter()
        .map(|(face, state)| {
            let joined = block_at(face.step(position)).is_some_and(|neighbour| connects(registry, neighbour, face.get_opposite(), connection));
            (*state, BlockState::Bool(joined))
        })
        .collect::<Vec<_>>();
    with_states(registry, block, &updates).unwrap_or(block)
}

pub fn connects(registry: &BlockRegistry, neighbour: BlockId, face: BlockFace, connection: &ConnectionComponent) -> bool {
    match registry.component::<ConnectionRuleComponent>(neighbour) {
        Some(rule) => rule.can_connect(face, &connection.id),
        None => connection.joins_plain_blocks,
    }
}

fn resolve_corner(registry: &BlockRegistry, block: BlockId, position: IVec3, component: &StairCornerComponent, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> BlockId {
    let Some(permutation) = registry.get_permutation(block) else {
        return block;
    };
    let Some(front) = component.facing.facing(permutation) else {
        return block;
    };
    let shape = corner_shape(registry, block, position, front, &component.flipped, &component.corner, block_at);
    with_states(registry, block, &[(component.corner.as_ref(), BlockState::from(shape))]).unwrap_or(block)
}

fn corner_shape(registry: &BlockRegistry, block: BlockId, position: IVec3, front: BlockFace, flipped: &str, corner: &str, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> &'static str {
    let left = front.rotate_y_ccw();
    let right = left.get_opposite();
    let me = registry.get_permutation(block);
    let flip = me.and_then(|permutation| permutation.get_state_value(flipped));
    let facing_of = |neighbour: BlockId| -> Option<BlockFace> {
        let stair = registry.component::<StairCornerComponent>(neighbour)?;
        let permutation = registry.get_permutation(neighbour)?;
        if permutation.get_state_value(stair.flipped.as_ref()) != flip {
            return None;
        }
        stair.facing.facing(permutation)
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

pub(crate) fn with_states(registry: &BlockRegistry, block: BlockId, updates: &[(&str, BlockState)]) -> Option<BlockId> {
    let permutation = registry.get_permutation(block)?;
    let mut states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (name.as_ref(), value.clone())).collect();
    for (name, value) in updates {
        if let Some(slot) = states.iter_mut().find(|(existing, _)| existing == name) {
            slot.1 = value.clone();
        }
    }
    registry.get_block_id_with_states(permutation.get_identifier(), &states)
}
