use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::state::common::PILLAR_AXIS;
use crate::{const_block, const_permutation};

pub static MANGROVE_LOG: BlockDefinition = const_block! {
    identifier: block_id::MANGROVE_LOG,
    states: [PILLAR_AXIS],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 153, g: 51, b: 51, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 10 },
        MineableComponent::hardness(2.0),
        SupportComponent::ALL,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["pillar_axis"] == "x") || (it["pillar_axis"] == "z"),
            components: [MapColorComponent { r: 129, g: 86, b: 49, a: 255 }]
        },
    ],
};
