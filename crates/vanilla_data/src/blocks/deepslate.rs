use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::loot_component::LootComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static DEEPSLATE: BlockDefinition = const_block! {
    identifier: block_id::DEEPSLATE,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        ExplosionResistanceComponent { resistance: 6.0 },
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        MineableComponent::hardness(3.0),
        LootComponent::item(block_id::COBBLED_DEEPSLATE),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
