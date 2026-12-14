use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static IRON_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::IRON_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        NoteInstrumentComponent { instrument: Instrument::IronXylophone },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        MineableComponent::hardness(5.0),
        TagsComponent::new(&[CowArc::Static("metal"), CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("minecraft:stone_tier_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
