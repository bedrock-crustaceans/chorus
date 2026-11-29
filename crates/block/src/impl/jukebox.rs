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

pub static JUKEBOX: BlockDefinition = const_block! {
    identifier: block_id::JUKEBOX,
    states: [],
    components: [
        BlockEntityComponent::movable("Jukebox"),
        RedstoneComponent::new(RedstoneDevice::Jukebox),
        InteractableComponent::always(),
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        MineableComponent::hardness(1.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
