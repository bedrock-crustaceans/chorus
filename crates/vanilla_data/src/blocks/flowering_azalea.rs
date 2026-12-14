use crate::block_id;
use crate::neighbor;
use crate::placement;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::placement_filter_component::PlacementFilterComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static FLOWERING_AZALEA: BlockDefinition = const_block! {
    identifier: block_id::FLOWERING_AZALEA,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        neighbor::NEEDS_SUPPORT,
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::default(),
        PlacementFilterComponent::new(placement::AZALEA),
        SupportComponent::NONE,
    ],
    permutations: [],
};
