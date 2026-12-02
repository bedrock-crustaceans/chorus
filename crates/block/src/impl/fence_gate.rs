use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static FENCE_GATE: BlockDefinition = const_block! {
    identifier: block_id::FENCE_GATE,
    states: [IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::FenceGate),
        InteractableComponent::always(),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        CollisionBoxComponent::enabled(false),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["minecraft:cardinal_direction"] == "south" || it["minecraft:cardinal_direction"] == "north") && it["open_bit"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.5, 0.25))]
        },
        const_permutation! {
            condition: |it| (it["minecraft:cardinal_direction"] == "west" || it["minecraft:cardinal_direction"] == "east") && it["open_bit"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 1.0))]
        },
    ],
};
