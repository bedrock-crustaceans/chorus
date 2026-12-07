use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static OBSIDIAN: BlockDefinition = const_block! {
    identifier: block_id::OBSIDIAN,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 1200.0 },
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        MineableComponent::hardness(35.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
