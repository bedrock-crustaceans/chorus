use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static SEA_LANTERN: BlockDefinition = const_block! {
    identifier: block_id::SEA_LANTERN,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.3 },
        NoteInstrumentComponent { instrument: Instrument::Hat },
        TransparentComponent { transparent: false },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
