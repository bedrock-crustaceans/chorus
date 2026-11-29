use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::loot_component::LootComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static STONE: BlockDefinition = const_block! {
    identifier: block_id::STONE,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::BassDrum },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
        LootComponent::item(block_id::COBBLESTONE),
    ],
    permutations: [],
};
