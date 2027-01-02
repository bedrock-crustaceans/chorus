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
use chorus_block::state::common::PILLAR_AXIS;
use chorus_block::{const_block, const_permutation};

pub static ACACIA_LOG: BlockDefinition = const_block! {
    identifier: block_id::ACACIA_LOG,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        ExplosionResistanceComponent { resistance: 2.0 },
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 10 },
        MineableComponent::hardness(2.0),
        TagsComponent::new(&[CowArc::Static("acacia"), CowArc::Static("log"), CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["pillar_axis"] == "x") || (it["pillar_axis"] == "z"),
            components: [MapColorComponent { r: 112, g: 112, b: 112, a: 255 }]
        },
    ],
};
