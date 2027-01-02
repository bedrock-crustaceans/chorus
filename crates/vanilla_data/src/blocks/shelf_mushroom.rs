use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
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
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{GROWTH_2, MINECRAFT_CARDINAL_DIRECTION};
use glam::Vec3;

pub static SHELF_MUSHROOM: BlockDefinition = const_block! {
    identifier: block_id::SHELF_MUSHROOM,
    states: [GROWTH_2, MINECRAFT_CARDINAL_DIRECTION],
    components: [
        placement::SHELF_MUSHROOM,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        MapColorComponent { r: 186, g: 133, b: 36, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::BROKEN_BY_WATER_AND_LAVA,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.1875, 0.5, 0.0), Vec3::new(0.625, 0.1875, 0.4375)),
    ],
    permutations: permutation_tables::shelf_mushroom::PERMUTATIONS,
};
