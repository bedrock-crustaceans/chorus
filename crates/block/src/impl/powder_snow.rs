use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;

pub static POWDER_SNOW: BlockDefinition = const_block! {
    identifier: block_id::POWDER_SNOW,
    states: [],
    components: [
        FallDamageComponent { multiplier: 0.0 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.25),
        liquid::BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
