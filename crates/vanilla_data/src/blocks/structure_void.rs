use crate::support_kind;
use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::const_block;

pub static STRUCTURE_VOID: BlockDefinition = const_block! {
    identifier: block_id::STRUCTURE_VOID,
    states: [],
    components: [
        ReplaceableComponent { replaceable: true },
        ExplosionResistanceComponent { resistance: 0.0 },
        LightDampeningComponent { dampening: 0 },
        InternalFrictionComponent { internal_friction: 0.95 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        liquid::BROKEN_BY_LAVA,
        CollisionBoxComponent::enabled(false),
        SolidComponent { solid: false },
        SupportComponent::new(SupportFaces::ALL, &[], support_kind::ONLY_CLING),
        CubeShapedComponent,
    ],
    permutations: [],
};
