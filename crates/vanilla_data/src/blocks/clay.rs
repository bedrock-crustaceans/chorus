use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static CLAY: BlockDefinition = const_block! {
    identifier: block_id::CLAY,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.6 },
        NoteInstrumentComponent { instrument: Instrument::Flute },
        MapColorComponent { r: 164, g: 168, b: 184, a: 255 },
        MineableComponent::hardness(0.6),
        TagsComponent::new(&[CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
