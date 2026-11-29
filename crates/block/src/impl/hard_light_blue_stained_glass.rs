use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;

pub static HARD_LIGHT_BLUE_STAINED_GLASS: BlockDefinition = const_block! {
    identifier: block_id::HARD_LIGHT_BLUE_STAINED_GLASS,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Hat },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 102, g: 153, b: 216, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
    ],
    permutations: [],
};
