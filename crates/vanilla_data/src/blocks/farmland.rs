use crate::block_id;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::MOISTURIZED_AMOUNT;
use glam::Vec3;

pub static FARMLAND: BlockDefinition = const_block! {
    identifier: block_id::FARMLAND,
    states: [MOISTURIZED_AMOUNT],
    components: [
        TransparentComponent { transparent: true },
        ExplosionResistanceComponent { resistance: 0.6 },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9375, 1.0)),
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.6),
        TagsComponent::new(&[CowArc::Static("dirt"), CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::new(SupportFaces::BOTTOM, support_kind::HOLDS_CLING),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9375, 1.0)),
    ],
    permutations: [],
};
