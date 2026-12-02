use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::BITE_COUNTER;

pub static CAKE: BlockDefinition = const_block! {
    identifier: block_id::CAKE,
    states: [BITE_COUNTER],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionShapeComponent::new(shape::cake),
    ],
    permutations: [],
};
