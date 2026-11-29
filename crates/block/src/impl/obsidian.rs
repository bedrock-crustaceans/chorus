use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static OBSIDIAN: BlockDefinition = const_block! {
    identifier: block_id::OBSIDIAN,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        MineableComponent::hardness(35.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
