use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static GOLD_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::GOLD_BLOCK,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bell },
        MapColorComponent { r: 250, g: 238, b: 77, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
