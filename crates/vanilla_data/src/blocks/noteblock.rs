use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_block_component::NoteBlockComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::signal_component::SignalComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static NOTEBLOCK: BlockDefinition = const_block! {
    identifier: block_id::NOTEBLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.8 },
        BlockEntityComponent::movable("Music"),
        NoteInstrumentComponent { instrument: Instrument::Bass },
        SignalComponent::DEVICE,
        NoteBlockComponent,
        InteractableComponent::always(),
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(0.8),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
