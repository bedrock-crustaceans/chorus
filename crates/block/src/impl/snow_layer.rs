use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::placement_filter_component::PlacementFilterComponent;
use crate::component::replaceable_component::ReplaceableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::placement;
use crate::shape;
use crate::state::common::{COVERED_BIT, HEIGHT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};

pub static SNOW_LAYER: BlockDefinition = const_block! {
    identifier: block_id::SNOW_LAYER,
    states: [COVERED_BIT, HEIGHT],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionShapeComponent::new(shape::snow_layer),
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SolidComponent { solid: false },
        PlacementFilterComponent::with_denied(placement::SNOW_LAYER, placement::SNOW_LAYER_DENIED),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["height"] == 3) || (it["height"] == 4) || (it["height"] == 5) || (it["height"] == 6) || (it["height"] == 7),
            components: [InternalFrictionComponent { internal_friction: 1.0 }]
        },
        const_permutation! {
            condition: |it| it["height"] == 7,
            components: [ReplaceableComponent { replaceable: false }]
        },
    ],
};
