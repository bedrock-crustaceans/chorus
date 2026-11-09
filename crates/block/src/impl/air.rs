use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::replaceable_component::ReplaceableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;

pub static AIR: BlockDefinition = const_block! {
    identifier: block_id::AIR,
    states: [],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
