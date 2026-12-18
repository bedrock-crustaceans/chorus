use crate::block_id;
use crate::signal;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::record_player_component::RecordPlayerComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static JUKEBOX: BlockDefinition = const_block! {
    identifier: block_id::JUKEBOX,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        BlockEntityComponent::movable("Jukebox"),
        RecordPlayerComponent,
        signal::EMITTING_SOURCE,
        InteractableComponent::always(),
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        MineableComponent::hardness(1.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
