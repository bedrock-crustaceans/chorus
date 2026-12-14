use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::loot_component::LootComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::tick::{GrassSpreadTick, RandomTickComponent};

pub static GRASS_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::GRASS_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.6 },
        RandomTickComponent::new(&GrassSpreadTick { bare: block_id::DIRT }),
        MineableComponent::hardness(0.6),
        LootComponent::item(block_id::DIRT),
        TagsComponent::new(&[CowArc::Static("dirt"), CowArc::Static("fertilize_area"), CowArc::Static("grass"), CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
