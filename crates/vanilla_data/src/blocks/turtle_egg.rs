use crate::block_id;
use crate::stacking;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{CRACKED_STATE, TURTLE_EGG_COUNT};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static TURTLE_EGG: BlockDefinition = const_block! {
    identifier: block_id::TURTLE_EGG,
    states: [CRACKED_STATE, TURTLE_EGG_COUNT],
    components: [
        stacking::TURTLE_EGGS,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.5 },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.2, 0.0, 0.2), Vec3::new(0.6, 0.45, 0.6)),
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.2, 0.0, 0.2), Vec3::new(0.6, 0.45, 0.6)),
    ],
    permutations: [],
};
