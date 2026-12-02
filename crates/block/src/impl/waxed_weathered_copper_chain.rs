use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::PILLAR_AXIS;

pub static WAXED_WEATHERED_COPPER_CHAIN: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_COPPER_CHAIN,
    states: [PILLAR_AXIS],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        CollisionShapeComponent::new(shape::chain),
    ],
    permutations: [],
};
