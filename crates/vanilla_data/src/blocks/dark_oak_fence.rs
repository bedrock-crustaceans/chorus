use crate::block_id;
use crate::permutation_tables;
use crate::support_kind;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};
use glam::Vec3;

pub static DARK_OAK_FENCE: BlockDefinition = const_block! {
    identifier: block_id::DARK_OAK_FENCE,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::new(SupportFaces::POST, support_kind::REFUSES_SETTLE),
        ConnectionComponent::FENCE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::FENCE]), ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.25)),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::fence::PERMUTATIONS,
};
