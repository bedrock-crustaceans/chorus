use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::placement_filter_component::PlacementFilterComponent;
use crate::const_block;
use crate::placement;
use crate::tick::vanilla::liquid;

pub static FLOWERING_AZALEA: BlockDefinition = const_block! {
    identifier: block_id::FLOWERING_AZALEA,
    states: [],
    components: [
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::default(),
        PlacementFilterComponent::new(placement::AZALEA),
    ],
    permutations: [],
};
