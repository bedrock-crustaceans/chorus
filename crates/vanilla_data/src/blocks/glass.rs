use crate::block_id;
use crate::support_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static GLASS: BlockDefinition = const_block! {
    identifier: block_id::GLASS,
    states: [],
    components: [
        TransparentComponent { transparent: true },
        RedstoneConductivityComponent { conductor: false },
        ExplosionResistanceComponent { resistance: 0.3 },
        NoteInstrumentComponent { instrument: Instrument::Hat },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_BUILDABLE),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
