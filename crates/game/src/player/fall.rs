use crate::actor::physics::BlockCollision;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use glam::{IVec3, Vec3};

pub fn is_standing(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, feet: Vec3) -> bool {
    let collision = BlockCollision {
        level,
        blocks,
        dimension,
        air: Some(blocks.air()),
        moving: None,
    };
    is_supported(&collision, feet)
}

fn is_supported(collision: &BlockCollision, feet: Vec3) -> bool {
    let (min_x, max_x) = ((feet.x - PLAYER_HALF_WIDTH).floor() as i32, (feet.x + PLAYER_HALF_WIDTH).floor() as i32);
    let (min_z, max_z) = ((feet.z - PLAYER_HALF_WIDTH).floor() as i32, (feet.z + PLAYER_HALF_WIDTH).floor() as i32);
    let below = (feet.y - GROUND_TOLERANCE).floor() as i32;

    (min_x..=max_x).any(|x| {
        (min_z..=max_z).any(|z| {
            (below - 1..=below).any(|y| {
                let mut supports = false;
                collision.collision_boxes(IVec3::new(x, y, z), &mut |box_min, box_max| {
                    supports |= box_min.x < feet.x + PLAYER_HALF_WIDTH
                        && box_max.x > feet.x - PLAYER_HALF_WIDTH
                        && box_min.z < feet.z + PLAYER_HALF_WIDTH
                        && box_max.z > feet.z - PLAYER_HALF_WIDTH
                        && box_max.y >= feet.y - GROUND_TOLERANCE
                        && box_min.y <= feet.y + GROUND_TOLERANCE;
                });
                supports
            })
        })
    })
}

pub const PLAYER_HALF_WIDTH: f32 = 0.3;

pub const GROUND_TOLERANCE: f32 = 0.05;
