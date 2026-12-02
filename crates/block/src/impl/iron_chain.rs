use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::PILLAR_AXIS;
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static IRON_CHAIN: BlockDefinition = const_block! {
    identifier: block_id::IRON_CHAIN,
    states: [PILLAR_AXIS],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        CollisionBoxComponent::new(Vec3::new(0.40625, 0.0, 0.40625), Vec3::new(0.1875, 1.0, 0.1875)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["pillar_axis"] == "z",
            components: [CollisionBoxComponent::new(Vec3::new(0.40625, 0.40625, 0.0), Vec3::new(0.1875, 0.1875, 1.0))]
        },
        const_permutation! {
            condition: |it| it["pillar_axis"] == "x",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.40625, 0.40625), Vec3::new(1.0, 0.1875, 0.1875))]
        },
    ],
};
