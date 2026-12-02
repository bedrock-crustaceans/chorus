use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{FACING_DIRECTION, POWERED_BIT};
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static WAXED_WEATHERED_LIGHTNING_ROD: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_LIGHTNING_ROD,
    states: [FACING_DIRECTION, POWERED_BIT],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.25)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["facing_direction"] == 2 || it["facing_direction"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.375, 0.0), Vec3::new(0.25, 0.25, 1.0))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4 || it["facing_direction"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.375, 0.375), Vec3::new(1.0, 0.25, 0.25))]
        },
    ],
};
