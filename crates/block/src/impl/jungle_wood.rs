use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::state::common::PILLAR_AXIS;

pub static JUNGLE_WOOD: BlockDefinition = const_block! {
    identifier: block_id::JUNGLE_WOOD,
    states: [PILLAR_AXIS],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 10 },
        MineableComponent::hardness(2.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
