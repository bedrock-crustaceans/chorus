use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static CHISELED_PACKED_ICE: BlockDefinition = const_block! {
    identifier: block_id::CHISELED_PACKED_ICE,
    states: [],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Chime },
        MapColorComponent { r: 160, g: 160, b: 255, a: 255 },
        MineableComponent::hardness(0.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
