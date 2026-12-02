use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::state::common::{DRIPSTONE_THICKNESS, HANGING};
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static POINTED_DRIPSTONE: BlockDefinition = const_block! {
    identifier: block_id::POINTED_DRIPSTONE,
    states: [DRIPSTONE_THICKNESS, HANGING],
    components: [
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["dripstone_thickness"] == "frustum",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.0, 0.5))]
        },
        const_permutation! {
            condition: |it| it["dripstone_thickness"] == "merge",
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 1.0, 0.375))]
        },
        const_permutation! {
            condition: |it| it["dripstone_thickness"] == "middle",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 1.0, 0.625))]
        },
        const_permutation! {
            condition: |it| it["dripstone_thickness"] == "tip" && it["hanging"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
        },
        const_permutation! {
            condition: |it| it["dripstone_thickness"] == "tip" && it["hanging"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
        },
    ],
};
