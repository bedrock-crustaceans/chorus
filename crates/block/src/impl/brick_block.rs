use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static BRICK_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::BRICK_BLOCK,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 153, g: 51, b: 51, a: 255 },
        MineableComponent::hardness(2.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
