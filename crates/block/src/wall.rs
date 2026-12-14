use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::CollisionBoxesComponent;
use crate::component::connection_component::{ConnectionComponent, ConnectionId};
use crate::component::obstacle_component::{Obstacle, ObstacleComponent};
use crate::shape::{connects, with_states};
use crate::state::block_state::BlockState;
use chorus_core::math::enums::block_face::BlockFace;
use glam::{IVec3, Vec3};

const ARM_STATES: [(BlockFace, &str); 4] = [
    (BlockFace::North, "wall_connection_type_north"),
    (BlockFace::East, "wall_connection_type_east"),
    (BlockFace::South, "wall_connection_type_south"),
    (BlockFace::West, "wall_connection_type_west"),
];
#[derive(Clone, Copy)]
struct ProbeBox {
    min: Vec3,
    max: Vec3,
}

impl ProbeBox {
    const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }
}

const ARM_PROBES: [(BlockFace, ProbeBox); 4] = [
    (BlockFace::North, ProbeBox::new(Vec3::new(0.3125, 0.0, 0.0), Vec3::new(0.6875, 1.0, 0.25))),
    (BlockFace::East, ProbeBox::new(Vec3::new(0.75, 0.0, 0.3125), Vec3::new(1.0, 1.0, 0.6875))),
    (BlockFace::South, ProbeBox::new(Vec3::new(0.3125, 0.0, 0.75), Vec3::new(0.6875, 1.0, 1.0))),
    (BlockFace::West, ProbeBox::new(Vec3::new(0.0, 0.0, 0.3125), Vec3::new(0.25, 1.0, 0.6875))),
];
const POST_PROBE: ProbeBox = ProbeBox::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 1.0, 0.75));
const PROBE_MARGIN: f32 = 0.01;
const POST_STATE: &str = "wall_post_bit";
const NONE: &str = "none";
const SHORT: &str = "short";
const TALL: &str = "tall";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Arm {
    None,
    Short,
    Tall,
}

impl Arm {
    fn label(self) -> &'static str {
        match self {
            Arm::None => NONE,
            Arm::Short => SHORT,
            Arm::Tall => TALL,
        }
    }

    fn joined(self) -> bool {
        self != Arm::None
    }
}

pub fn derives_walls(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.component::<ConnectionComponent>(block).is_some_and(|connection| connection.id == ConnectionId::WALL)
        && registry.get_permutation(block).is_some_and(|permutation| permutation.get_state_value(POST_STATE).is_some())
}

pub fn resolve(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> BlockId {
    let Some(connection) = registry.component::<ConnectionComponent>(block) else {
        return block;
    };
    let above = block_at(position + IVec3::Y);
    let overlaps = |probe: ProbeBox| above.is_some_and(|above| reaches_into(registry, above, probe));
    let arm = |face: BlockFace| {
        let joined = block_at(face.step(position)).is_some_and(|neighbour| connects(registry, neighbour, face.get_opposite(), connection));
        match (joined, arm_probe(face)) {
            (false, _) => Arm::None,
            (true, Some(probe)) if overlaps(probe) => Arm::Tall,
            (true, _) => Arm::Short,
        }
    };
    let [north, east, south, west] = ARM_STATES.map(|(face, _)| arm(face));
    let post = needs_post(registry, above, overlaps(POST_PROBE), [north, east, south, west]);
    let mut updates: Vec<(&str, BlockState)> = ARM_STATES
        .iter()
        .zip([north, east, south, west])
        .map(|((_, state), arm)| (*state, BlockState::from(arm.label())))
        .collect();
    updates.push((POST_STATE, BlockState::Bool(post)));
    with_states(registry, block, &updates).unwrap_or(block)
}

fn needs_post(registry: &BlockRegistry, above: Option<BlockId>, post_covered: bool, [north, east, south, west]: [Arm; 4]) -> bool {
    let above_is_post = above
        .and_then(|above| registry.get_permutation(above))
        .and_then(|permutation| permutation.get_state_value(POST_STATE))
        .is_some_and(|value| *value == BlockState::Bool(true));
    if above_is_post {
        return true;
    }
    let straight_north_south = north.joined() && north == south && !east.joined() && !west.joined();
    let straight_east_west = !north.joined() && !south.joined() && east.joined() && east == west;
    if !post_covered {
        return !(straight_north_south || straight_east_west);
    }
    if straight_north_south {
        return north == Arm::Short;
    }
    east == Arm::Short || !straight_east_west
}

fn arm_probe(face: BlockFace) -> Option<ProbeBox> {
    ARM_PROBES.iter().find(|(own, _)| *own == face).map(|(_, probe)| *probe)
}

fn reaches_into(registry: &BlockRegistry, above: BlockId, probe: ProbeBox) -> bool {
    extents(registry, above).into_iter().any(|(min, max)| {
        let low = Vec3::new(min.x, min.y + 1.0 - PROBE_MARGIN, min.z);
        let high = Vec3::new(max.x, max.y + 1.0 + PROBE_MARGIN, max.z);
        low.cmplt(probe.max).all() && high.cmpgt(probe.min).all()
    })
}

fn extents(registry: &BlockRegistry, block: BlockId) -> Vec<(Vec3, Vec3)> {
    let Some(components) = registry.get_components(block) else {
        return Vec::new();
    };
    if let Some(boxes) = components.get::<CollisionBoxesComponent>() {
        return boxes.volumes.iter().map(|volume| (volume.origin, volume.origin + volume.size)).collect();
    }
    match components.get::<CollisionBoxComponent>() {
        Some(collision) if collision.enabled => vec![(collision.origin, collision.origin + collision.size)],
        Some(_) => Vec::new(),
        None if components.get::<ObstacleComponent>().is_some_and(|obstacle| obstacle.0 == Obstacle::Passable) => Vec::new(),
        None => vec![(Vec3::ZERO, Vec3::ONE)],
    }
}
