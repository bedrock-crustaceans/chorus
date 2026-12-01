use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::crafting_table_component::CraftingTableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static CRAFTING_TABLE: BlockDefinition = const_block! {
    identifier: block_id::CRAFTING_TABLE,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        SupportComponent::ALL,
        CraftingTableComponent,
    ],
    permutations: [],
};
