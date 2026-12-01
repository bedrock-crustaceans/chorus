use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::gravity_component::GravityComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::{FallingTick, TickComponent};

pub static GRAVEL: BlockDefinition = const_block! {
    identifier: block_id::GRAVEL,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Snare },
        NoteInstrumentComponent { instrument: Instrument::Snare },
        GravityComponent,
        TickComponent::new(2, &FallingTick),
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(0.6),
        SupportComponent::ALL,
    ],
    permutations: [],
};
