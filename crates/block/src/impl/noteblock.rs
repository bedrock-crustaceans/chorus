use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static NOTEBLOCK: BlockDefinition = const_block! {
    identifier: block_id::NOTEBLOCK,
    states: [],
    components: [
        BlockEntityComponent::movable("Music"),
        NoteInstrumentComponent { instrument: Instrument::Bass },
        RedstoneComponent::new(RedstoneDevice::NoteBlock),
        InteractableComponent::always(),
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(0.8),
        SupportComponent::ALL,
    ],
    permutations: [],
};
