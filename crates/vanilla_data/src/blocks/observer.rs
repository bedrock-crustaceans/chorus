use crate::block_id;
use crate::placement;
use crate::signal;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::observer_component::ObserverComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_FACING_DIRECTION, POWERED_BIT};

pub static OBSERVER: BlockDefinition = const_block! {
    identifier: block_id::OBSERVER,
    states: [MINECRAFT_FACING_DIRECTION, POWERED_BIT],
    components: [
        ExplosionResistanceComponent { resistance: 3.0 },
        signal::OBSERVER,
        ObserverComponent,
        placement::OBSERVER,
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
