use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static LIGHT_BLUE_WOOL: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_BLUE_WOOL,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.8 },
        NoteInstrumentComponent { instrument: Instrument::Guitar },
        MapColorComponent { r: 102, g: 153, b: 216, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        MineableComponent::hardness(0.8),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
