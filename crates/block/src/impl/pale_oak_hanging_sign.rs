use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{ATTACHED_BIT, FACING_DIRECTION, GROUND_SIGN_DIRECTION, HANGING};
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static PALE_OAK_HANGING_SIGN: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_HANGING_SIGN,
    states: [ATTACHED_BIT, FACING_DIRECTION, GROUND_SIGN_DIRECTION, HANGING],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["facing_direction"] == 0 || it["facing_direction"] == 1 || it["facing_direction"] == 4 || it["facing_direction"] == 5) && it["hanging"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.875, 0.0), Vec3::new(0.25, 0.125, 1.0))]
        },
        const_permutation! {
            condition: |it| (it["facing_direction"] == 2 || it["facing_direction"] == 3) && it["hanging"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.875, 0.375), Vec3::new(1.0, 0.125, 0.25))]
        },
    ],
};
