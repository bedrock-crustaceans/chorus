use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::state::common::PILLAR_AXIS;
use crate::{const_block, const_permutation};

pub static PALE_OAK_LOG: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_LOG,
    states: [PILLAR_AXIS],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 10 },
        MineableComponent::hardness(2.0),
        SupportComponent::ALL,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["pillar_axis"] == "x") || (it["pillar_axis"] == "z"),
            components: [MapColorComponent { r: 112, g: 112, b: 112, a: 255 }]
        },
    ],
};
