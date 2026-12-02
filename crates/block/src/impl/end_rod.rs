use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::FACING_DIRECTION;
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static END_ROD: BlockDefinition = const_block! {
    identifier: block_id::END_ROD,
    states: [FACING_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        LightEmissionComponent { emission: 14 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.25)),
        liquid::BROKEN_BY_WATER,
        SolidComponent { solid: false },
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
