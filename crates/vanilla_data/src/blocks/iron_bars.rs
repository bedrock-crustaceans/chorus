use crate::block_id;
use crate::permutation_tables;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};
use glam::Vec3;

pub static IRON_BARS: BlockDefinition = const_block! {
    identifier: block_id::IRON_BARS,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 6.0 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("metal"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::POST,
        ConnectionComponent::THIN_FENCE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::WALL, ConnectionId::THIN_FENCE]), ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.4375), Vec3::new(0.125, 1.0, 0.125)),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::pane::PERMUTATIONS,
};
