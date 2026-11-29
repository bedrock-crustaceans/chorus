use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static CLAY: BlockDefinition = const_block! {
    identifier: block_id::CLAY,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Flute },
        MapColorComponent { r: 164, g: 168, b: 184, a: 255 },
        MineableComponent::hardness(0.6),
        SupportComponent::ALL,
    ],
    permutations: [],
};
