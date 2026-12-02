use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::state::common::{MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT, POWERED_SHELF_TYPE};
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static PALE_OAK_SHELF: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_SHELF,
    states: [MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT, POWERED_SHELF_TYPE],
    components: [
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.3125)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["minecraft:cardinal_direction"] == "west",
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["minecraft:cardinal_direction"] == "north",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.6875), Vec3::new(1.0, 1.0, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:cardinal_direction"] == "east",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
        },
    ],
};
