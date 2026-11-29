use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static PALE_OAK_PLANKS: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_PLANKS,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
