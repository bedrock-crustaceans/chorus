use crate::block_id;
use crate::permutation_tables;
use crate::tick::liquid;
use crate::window_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static DAMAGED_ANVIL: BlockDefinition = const_block! {
    identifier: block_id::DAMAGED_ANVIL,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 1200.0 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        WindowComponent { window: window_kind::ANVIL, opening: None },
        liquid::CONTAINS_WATER,
    ],
    permutations: permutation_tables::anvil::PERMUTATIONS,
};
