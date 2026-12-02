use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{DOOR_HINGE_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT, UPPER_BLOCK_BIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static WAXED_OXIDIZED_COPPER_DOOR: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_DOOR,
    states: [DOOR_HINGE_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT, UPPER_BLOCK_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::Door),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 22, g: 126, b: 134, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1825))]
        },
        const_permutation! {
            condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == true),
            components: [CollisionBoxComponent::new(Vec3::new(0.8175, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8175), Vec3::new(1.0, 1.0, 0.1825))]
        },
    ],
};
