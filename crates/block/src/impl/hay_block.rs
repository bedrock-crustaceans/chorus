use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::state::common::{DEPRECATED, PILLAR_AXIS};

pub static HAY_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::HAY_BLOCK,
    states: [DEPRECATED, PILLAR_AXIS],
    components: [
        FallDamageComponent { multiplier: 0.2 },
        NoteInstrumentComponent { instrument: Instrument::Banjo },
        MapColorComponent { r: 229, g: 229, b: 51, a: 255 },
        FlammableComponent { catch_chance: 60, destroy_chance: 20 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
