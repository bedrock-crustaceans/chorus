use crate::block_id;
use crate::connection;
use crate::permutation_tables;
use crate::placement;
use crate::shape;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CORNER, UPSIDE_DOWN_BIT, WEIRDO_DIRECTION};
use chorus_core::math::enums::block_face::BlockFace;

pub static DARK_OAK_STAIRS: BlockDefinition = const_block! {
    identifier: block_id::DARK_OAK_STAIRS,
    states: [UPSIDE_DOWN_BIT, WEIRDO_DIRECTION, MINECRAFT_CORNER],
    components: [
        placement::STAIRS,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        shape::STAIRCASE,
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        LightDampeningComponent { dampening: 15 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:cornerable_stairs"), CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::East)),
        SelectionBoxComponent::full(),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::stairs::PERMUTATIONS,
};
