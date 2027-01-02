use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::{DIRECTION, HONEY_LEVEL};

pub static BEEHIVE: BlockDefinition = const_block! {
    identifier: block_id::BEEHIVE,
    states: [DIRECTION, HONEY_LEVEL],
    components: [
        placement::DIRECTION_FACING_PLAYER,
        BlockEntityComponent::movable("Beehive"),
        ExplosionResistanceComponent { resistance: 0.6 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(0.6),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
