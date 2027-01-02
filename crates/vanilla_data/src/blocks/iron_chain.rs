use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;
use glam::Vec3;

pub static IRON_CHAIN: BlockDefinition = const_block! {
    identifier: block_id::IRON_CHAIN,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 6.0 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.40625, 0.0, 0.40625), Vec3::new(0.1875, 1.0, 0.1875)),
    ],
    permutations: permutation_tables::chain::PERMUTATIONS,
};
