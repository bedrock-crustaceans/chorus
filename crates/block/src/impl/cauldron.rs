use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::shape;
use crate::state::common::{CAULDRON_LIQUID, FILL_LEVEL};
use crate::{const_block, const_permutation};

pub static CAULDRON: BlockDefinition = const_block! {
    identifier: block_id::CAULDRON,
    states: [CAULDRON_LIQUID, FILL_LEVEL],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 3 },
        MineableComponent::hardness(2.0),
        CollisionShapeComponent::new(shape::cauldron),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["cauldron_liquid"] == "lava",
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
