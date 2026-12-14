use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static SOUL_SOIL: BlockDefinition = const_block! {
    identifier: block_id::SOUL_SOIL,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.5 },
        MovementComponent {
            soul_speed_surface: true,
            ..MovementComponent::DEFAULT
        },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        MineableComponent::hardness(1.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
