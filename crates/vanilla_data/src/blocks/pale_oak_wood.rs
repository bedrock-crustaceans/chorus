use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static PALE_OAK_WOOD: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_WOOD,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        ExplosionResistanceComponent { resistance: 2.0 },
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 10 },
        MineableComponent::hardness(2.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
