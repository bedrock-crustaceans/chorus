use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::selection_box_component::{SelectionBoxComponent, ShapeContext};
use crate::connection::ConnectionContext;
use crate::state::block_state::BlockState;
use atomicow::CowArc;
use chorus_core::math::Aabb;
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

pub fn derive_wall(context: &ConnectionContext) -> Option<Vec<(CowArc<'static, str>, BlockState)>> {
    let registry = context.registry;
    registry.get_permutation(context.block)?.get_state_value(POST_STATE)?;
    let position = context.position;
    let above = (context.block_at)(position + IVec3::Y);
    let above_context = above.map(|block| ShapeContext {
        registry,
        block,
        position: position + IVec3::Y,
        block_at: context.block_at,
    });
    let overlaps = |probe: ProbeBox| above_context.as_ref().is_some_and(|above| reaches_into(above, probe));
    let arm = |face: BlockFace| match (context.joined(face), arm_probe(face)) {
        (false, _) => Arm::None,
        (true, Some(probe)) if overlaps(probe) => Arm::Tall,
        (true, _) => Arm::Short,
    };
    let arms = ARM_STATES.map(|(face, _)| arm(face));
    let post = needs_post(registry, above, overlaps(POST_PROBE), arms);
    let mut updates: Vec<(CowArc<'static, str>, BlockState)> = ARM_STATES.iter().zip(arms).map(|((_, state), arm)| (CowArc::Static(*state), BlockState::from(arm.label()))).collect();
    updates.push((CowArc::Static(POST_STATE), BlockState::Bool(post)));
    Some(updates)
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

fn reaches_into(context: &ShapeContext, probe: ProbeBox) -> bool {
    extents(context).into_iter().any(|Aabb { min, max }| {
        let low = Vec3::new(min.x, min.y + 1.0 - PROBE_MARGIN, min.z);
        let high = Vec3::new(max.x, max.y + 1.0 + PROBE_MARGIN, max.z);
        low.cmplt(probe.max).all() && high.cmpgt(probe.min).all()
    })
}

fn extents(context: &ShapeContext) -> Option<Aabb> {
    let components = context.registry.get_components(context.block)?;
    let selection = components.get::<SelectionBoxComponent>().copied().unwrap_or_default();
    Some(selection.extents(context))
}
