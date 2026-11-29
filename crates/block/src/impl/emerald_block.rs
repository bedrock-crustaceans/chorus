use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static EMERALD_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::EMERALD_BLOCK,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bit },
        MapColorComponent { r: 0, g: 217, b: 58, a: 255 },
        MineableComponent::hardness(5.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
