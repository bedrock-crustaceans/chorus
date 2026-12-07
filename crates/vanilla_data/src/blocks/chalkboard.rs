use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::const_block;
use chorus_block::state::common::DIRECTION_16;

pub static CHALKBOARD: BlockDefinition = const_block! {
    identifier: block_id::CHALKBOARD,
    states: [DIRECTION_16],
    components: [
        ExplosionResistanceComponent { resistance: 1.0 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
    ],
    permutations: [],
};
