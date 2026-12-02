use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::movement_component::MovementComponent;
use crate::component::replaceable_component::ReplaceableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::DRAG_DOWN;
use crate::tick::vanilla::liquid;

pub static BUBBLE_COLUMN: BlockDefinition = const_block! {
    identifier: block_id::BUBBLE_COLUMN,
    states: [DRAG_DOWN],
    components: [
        MovementComponent { bubble_column_drag_state: Some("drag_down"), ..MovementComponent::DEFAULT },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 64, g: 64, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::enabled(false),
    ],
    permutations: [],
};
