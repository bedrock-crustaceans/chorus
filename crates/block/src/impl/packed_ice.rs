use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::friction_component::FrictionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static PACKED_ICE: BlockDefinition = const_block! {
    identifier: block_id::PACKED_ICE,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Chime },
        MapColorComponent { r: 160, g: 160, b: 255, a: 255 },
        FrictionComponent { friction: 0.98 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
