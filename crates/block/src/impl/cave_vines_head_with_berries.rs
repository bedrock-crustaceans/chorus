use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::climbable_component::ClimbableComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::GROWING_PLANT_AGE;
use crate::tick::vanilla::liquid;

pub static CAVE_VINES_HEAD_WITH_BERRIES: BlockDefinition = const_block! {
    identifier: block_id::CAVE_VINES_HEAD_WITH_BERRIES,
    states: [GROWING_PLANT_AGE],
    components: [
        ClimbableComponent { climbable: true },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightEmissionComponent { emission: 14 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::enabled(false),
    ],
    permutations: [],
};
