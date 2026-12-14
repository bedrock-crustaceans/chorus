use crate::block_id;
use crate::neighbor;
use crate::placement;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::placement_filter_component::PlacementFilterComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::velocity_scale_component::VelocityScaleComponent;
use chorus_block::state::common::GROWTH_8;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static SWEET_BERRY_BUSH: BlockDefinition = const_block! {
    identifier: block_id::SWEET_BERRY_BUSH,
    states: [GROWTH_8],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        neighbor::NEEDS_SUPPORT,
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
        TagsComponent::new(&[CowArc::Static("minecraft:crop")]),
        SupportComponent::NONE,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["growth"] == 1) || (it["growth"] == 2) || (it["growth"] == 3) || (it["growth"] == 4) || (it["growth"] == 5) || (it["growth"] == 6) || (it["growth"] == 7),
            components: [MineableComponent::hardness(0.25)]
        },
    ],
};
