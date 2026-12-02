use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::MINECRAFT_BLOCK_FACE;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static LARGE_AMETHYST_BUD: BlockDefinition = const_block! {
    identifier: block_id::LARGE_AMETHYST_BUD,
    states: [MINECRAFT_BLOCK_FACE],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        LightEmissionComponent { emission: 4 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.5),
        CollisionBoxComponent::new(Vec3::new(0.1875, 0.6875, 0.1875), Vec3::new(0.625, 0.3125, 0.625)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "up",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 0.3125, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "north",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.6875), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "south",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.0), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "west",
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "east",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
    ],
};
