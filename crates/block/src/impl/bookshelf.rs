use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static BOOKSHELF: BlockDefinition = const_block! {
    identifier: block_id::BOOKSHELF,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 20 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
