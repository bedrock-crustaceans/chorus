use crate::block_id;
use crate::connection;
use crate::permutation_tables;
use crate::signal;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::FACING_DIRECTION;
use chorus_core::math::enums::block_face::BlockFace;

pub static STICKY_PISTON_ARM_COLLISION: BlockDefinition = const_block! {
    identifier: block_id::STICKY_PISTON_ARM_COLLISION,
    states: [FACING_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 1.5 },
        signal::STICKY_PISTON_ARM,
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::new(SupportFaces::BOTTOM, support_kind::REFUSES_CLING),
        ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::Down)),
        SelectionBoxComponent::full(),
    ],
    permutations: permutation_tables::piston_arm::PERMUTATIONS,
};
