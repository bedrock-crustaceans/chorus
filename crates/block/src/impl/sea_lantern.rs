use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;

pub static SEA_LANTERN: BlockDefinition = const_block! {
    identifier: block_id::SEA_LANTERN,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Hat },
        TransparentComponent { transparent: false },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
    ],
    permutations: [],
};
