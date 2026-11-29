use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static END_STONE: BlockDefinition = const_block! {
    identifier: block_id::END_STONE,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
