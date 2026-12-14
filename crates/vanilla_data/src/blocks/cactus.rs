use crate::block_id;
use crate::neighbor;
use crate::placement;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::placement_filter_component::PlacementFilterComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::AGE_16;
use glam::Vec3;

pub static CACTUS: BlockDefinition = const_block! {
    identifier: block_id::CACTUS,
    states: [AGE_16],
    components: [
        ExplosionResistanceComponent { resistance: 0.4 },
        neighbor::NEEDS_SUPPORT,
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.4),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.9375, 0.875)),
        liquid::CONTAINS_WATER,
        PlacementFilterComponent::new(placement::CACTUS).stacking(),
        SupportComponent::NONE,
    ],
    permutations: [],
};
