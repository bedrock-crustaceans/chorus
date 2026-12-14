use crate::block_id;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;

pub static CRAFTING_TABLE: BlockDefinition = const_block! {
    identifier: block_id::CRAFTING_TABLE,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 2.5 },
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        WindowComponent { window: window_kind::CRAFTING_TABLE, opening: None },
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
