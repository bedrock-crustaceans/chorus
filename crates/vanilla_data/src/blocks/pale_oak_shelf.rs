use crate::block_id;
use crate::connection;
use crate::permutation_tables;
use crate::placement;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT, POWERED_SHELF_TYPE};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PALE_OAK_SHELF: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_SHELF,
    states: [MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT, POWERED_SHELF_TYPE],
    components: [
        placement::FACING_PLAYER,
        BlockEntityComponent::movable("Shelf"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("not_feature_replaceable")]),
        SupportComponent::new(SupportFaces::NONE.with(BlockFace::North, SupportFace::All), support_kind::REFUSES_CLING),
        ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::North)),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.3125)),
    ],
    permutations: permutation_tables::shelf::PERMUTATIONS,
};
