use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::{FallingTick, TickComponent};

pub static SAND: BlockDefinition = const_block! {
    identifier: block_id::SAND,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Snare },
        NoteInstrumentComponent { instrument: Instrument::Snare },
        BlockMechanicComponent::new(BlockMechanic::Falling),
        TickComponent::new(2, &FallingTick),
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
