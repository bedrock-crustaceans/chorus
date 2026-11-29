use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static PUMPKIN: BlockDefinition = const_block! {
    identifier: block_id::PUMPKIN,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Didgeridoo },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
