use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use glam::Vec3;

pub static MUD: BlockDefinition = const_block! {
    identifier: block_id::MUD,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.5 },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 1.0)),
        MapColorComponent { r: 87, g: 92, b: 92, a: 255 },
        MineableComponent::hardness(0.5),
        TagsComponent::new(&[CowArc::Static("dirt"), CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
