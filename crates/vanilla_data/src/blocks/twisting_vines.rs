use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::climbable_component::ClimbableComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::{SelectionBoxComponent, ShapeContext};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::TWISTING_VINES_AGE;
use chorus_core::math::Aabb;
use glam::{IVec3, Vec3};

fn shape(context: &ShapeContext) -> Aabb {
    if context.same_block_at(IVec3::Y) {
        Aabb::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.9375, 1.0, 0.9375))
    } else {
        Aabb::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 0.9375, 0.75))
    }
}

pub static TWISTING_VINES: BlockDefinition = const_block! {
    identifier: block_id::TWISTING_VINES,
    states: [TWISTING_VINES_AGE],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        ClimbableComponent { climbable: true },
        MapColorComponent { r: 76, g: 127, b: 153, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::BROKEN_BY_WATER,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::Dynamic(shape),
    ],
    permutations: [],
};
