use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static NETHERRACK: BlockDefinition = const_block! {
    identifier: block_id::NETHERRACK,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 112, g: 2, b: 0, a: 255 },
        MineableComponent::hardness(0.4),
        SupportComponent::ALL,
    ],
    permutations: [],
};
