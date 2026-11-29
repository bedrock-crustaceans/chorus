use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static BLACK_WOOL: BlockDefinition = const_block! {
    identifier: block_id::BLACK_WOOL,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Guitar },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        MineableComponent::hardness(0.8),
        SupportComponent::ALL,
    ],
    permutations: [],
};
