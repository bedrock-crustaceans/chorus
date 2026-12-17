use crate::block_id;
use crate::support_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::const_block;

pub static BEACON: BlockDefinition = const_block! {
    identifier: block_id::BEACON,
    states: [],
    components: [
        BlockEntityComponent::movable("Beacon"),
        RedstoneConductivityComponent { conductor: false },
        ExplosionResistanceComponent { resistance: 3.0 },
        NoteInstrumentComponent { instrument: Instrument::Hat },
        MapColorComponent { r: 92, g: 219, b: 213, a: 255 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 14 },
        MineableComponent::hardness(3.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_BUILDABLE),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
