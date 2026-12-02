use crate::collision::Aabb;
use crate::parameters::MovementParameters;
use crate::state::MovementState;
use crate::world::{CollisionWorld, Fluid, Liquid};
use glam::{IVec3, Vec3};

const HORIZONTAL: [IVec3; 4] = [IVec3::new(0, 0, -1), IVec3::new(1, 0, 0), IVec3::new(0, 0, 1), IVec3::new(-1, 0, 0)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sensing {
    pub in_lava: bool,
}

pub(super) fn sense(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld) -> Sensing {
    let fluid = &parameters.fluid;
    let aabb = state.aabb();
    let lava_box = aabb.shrink(fluid.lava_box_inset);
    let lava = liquid_blocks(world, &lava_box, Fluid::Lava);
    let (found, blocks, gathered) = if lava.is_empty() {
        let water_box = aabb.shrink(fluid.water_box_inset);
        let water = liquid_blocks(world, &water_box, Fluid::Water);
        ((!water.is_empty()).then_some(Fluid::Water), water, water_box)
    } else {
        (Some(Fluid::Lava), lava, lava_box)
    };

    if let Some(found) = found
        && should_apply_flow(world, &gathered, &blocks, found)
    {
        let strength = match found {
            Fluid::Water => fluid.water_flow_strength,
            Fluid::Lava => fluid.lava_flow_strength,
        };
        let total = blocks.iter().fold(Vec3::ZERO, |total, block| total + flow(parameters, world, *block, found));
        let length = total.length();
        if length > 0.0 {
            let direction = if length >= fluid.flow_epsilon { total / length } else { Vec3::ZERO };
            state.velocity += direction * strength;
        }
    }

    let in_water = found == Some(Fluid::Water);
    if in_water {
        state.fall_distance = 0.0;
    }
    if found == Some(Fluid::Lava) {
        state.fall_distance *= fluid.lava_fall_scale;
    }
    state.was_in_water = in_water;
    state.head_in_water = in_water && is_under_liquid(world, state.position, state.position.y + state.dimensions.breathing_height, Fluid::Water);

    Sensing { in_lava: found == Some(Fluid::Lava) }
}

pub(super) fn liquid_blocks(world: &dyn CollisionWorld, aabb: &Aabb, fluid: Fluid) -> Vec<IVec3> {
    let (from, to) = aabb.block_range();
    let mut blocks = Vec::new();
    for y in from.y..=to.y {
        for z in from.z..=to.z {
            for x in from.x..=to.x {
                let block = IVec3::new(x, y, z);
                if world.properties(block).fluid() == Some(fluid) {
                    blocks.push(block);
                }
            }
        }
    }
    blocks
}

pub(super) fn contains_liquid(world: &dyn CollisionWorld, aabb: &Aabb) -> bool {
    let (from, to) = aabb.block_range();
    (from.y..=to.y).any(|y| (from.z..=to.z).any(|z| (from.x..=to.x).any(|x| world.properties(IVec3::new(x, y, z)).liquid.is_some())))
}

pub(super) fn is_under_liquid(world: &dyn CollisionWorld, position: Vec3, height: f32, fluid: Fluid) -> bool {
    let block = IVec3::new(position.x.floor() as i32, height.floor() as i32, position.z.floor() as i32);
    world.properties(block).liquid.is_some_and(|liquid| liquid.fluid == fluid && height < liquid.surface(block.y))
}

fn depth_of(world: &dyn CollisionWorld, block: IVec3, fluid: Fluid) -> Option<i32> {
    world.properties(block).liquid.filter(|liquid| liquid.fluid == fluid).map(|liquid| liquid.flow_depth())
}

fn should_apply_flow(world: &dyn CollisionWorld, aabb: &Aabb, blocks: &[IVec3], fluid: Fluid) -> bool {
    let flowing = |block: IVec3| world.properties(block).liquid.is_some_and(|liquid: Liquid| liquid.fluid == fluid && liquid.depth > 0);
    let (from, to) = aabb.block_range();
    let outward = |block: IVec3| {
        [
            (block.z == from.z, IVec3::NEG_Z),
            (block.x == to.x, IVec3::X),
            (block.z == to.z, IVec3::Z),
            (block.x == from.x, IVec3::NEG_X),
        ]
        .into_iter()
        .filter_map(move |(edge, offset)| edge.then_some(block + offset))
    };
    blocks.iter().any(|&block| flowing(block)) || blocks.iter().any(|&block| outward(block).any(flowing))
}

fn can_flow_through(world: &dyn CollisionWorld, block: IVec3) -> bool {
    let properties = world.properties(block);
    properties.liquid.is_some() || !properties.blocks_motion
}

fn normalize(parameters: &MovementParameters, vector: Vec3) -> Vec3 {
    let length = vector.length();
    if length < parameters.fluid.flow_epsilon { Vec3::ZERO } else { vector / length }
}

fn flow(parameters: &MovementParameters, world: &dyn CollisionWorld, block: IVec3, fluid: Fluid) -> Vec3 {
    let own = depth_of(world, block, fluid).unwrap_or(-1);
    let mut total = Vec3::ZERO;
    for offset in HORIZONTAL {
        let neighbour = block + offset;
        let difference = match depth_of(world, neighbour, fluid) {
            Some(depth) => (can_flow_through(world, neighbour) && can_flow_through(world, block)).then_some(depth - own),
            None if world.properties(neighbour).blocks_motion => None,
            None => depth_of(world, neighbour - IVec3::Y, fluid).map(|depth| depth - own + 8),
        };
        if let Some(difference) = difference {
            total += (offset * difference).as_vec3();
        }
    }
    let falling = world.properties(block).liquid.is_some_and(|liquid| liquid.fluid == fluid && liquid.is_falling());
    if falling
        && HORIZONTAL
            .iter()
            .any(|&offset| world.properties(block + offset).solid || world.properties(block + offset + IVec3::Y).solid)
    {
        total = normalize(parameters, total);
        total.y -= parameters.fluid.falling_flow_drop;
    }
    normalize(parameters, total)
}
