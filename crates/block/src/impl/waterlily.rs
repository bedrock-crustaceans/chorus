use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::placement_filter_component::PlacementFilterComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::placement;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static WATERLILY: BlockDefinition = const_block! {
    identifier: block_id::WATERLILY,
    states: [],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.015625, 0.875)),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        PlacementFilterComponent::new(placement::WATERLILY),
    ],
    permutations: [],
};
