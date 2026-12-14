use crate::block_id;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{HEAD_PIECE_BIT, MINECRAFT_CARDINAL_DIRECTION, OCCUPIED_BIT};
use glam::Vec3;

pub static STRAW_BED: BlockDefinition = const_block! {
    identifier: block_id::STRAW_BED,
    states: [HEAD_PIECE_BIT, MINECRAFT_CARDINAL_DIRECTION, OCCUPIED_BIT],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.2 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5625, 1.0)),
        liquid::BROKEN_BY_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_hoe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0)),
    ],
    permutations: [],
};
