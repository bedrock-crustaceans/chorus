use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::placement_filter_component::PlacementFilterComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::component::velocity_scale_component::VelocityScaleComponent;
use crate::placement;
use crate::state::common::GROWTH_8;
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static SWEET_BERRY_BUSH: BlockDefinition = const_block! {
    identifier: block_id::SWEET_BERRY_BUSH,
    states: [GROWTH_8],
    components: [
        VelocityScaleComponent { scale: Vec3::new(0.8, 0.75, 0.8) },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        PlacementFilterComponent::new(placement::VEGETATION),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["growth"] == 1) || (it["growth"] == 2) || (it["growth"] == 3) || (it["growth"] == 4) || (it["growth"] == 5) || (it["growth"] == 6) || (it["growth"] == 7),
            components: [MineableComponent::hardness(0.25)]
        },
    ],
};
