use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::BITE_COUNTER;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static CAKE: BlockDefinition = const_block! {
    identifier: block_id::CAKE,
    states: [BITE_COUNTER],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.5, 0.875)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["bite_counter"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.0625), Vec3::new(0.75, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.0625), Vec3::new(0.625, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.0625), Vec3::new(0.5, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 4,
            components: [CollisionBoxComponent::new(Vec3::new(0.5625, 0.0, 0.0625), Vec3::new(0.375, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0625), Vec3::new(0.25, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 6,
            components: [CollisionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0625), Vec3::new(0.125, 0.5, 0.875))]
        },
    ],
};
