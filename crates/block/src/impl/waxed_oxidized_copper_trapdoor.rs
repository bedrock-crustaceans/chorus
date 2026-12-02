use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static WAXED_OXIDIZED_COPPER_TRAPDOOR: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_TRAPDOOR,
    states: [DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::Trapdoor),
        InteractableComponent::always(),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.1825, 1.0)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["open_bit"] == false && it["upside_down_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.8175, 0.0), Vec3::new(1.0, 0.1825, 1.0))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 0 && it["open_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 1 && it["open_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.8175, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 2 && it["open_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1825))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 3 && it["open_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8175), Vec3::new(1.0, 1.0, 0.1825))]
        },
    ],
};
