use crate::attachment;
use crate::block_id;
use crate::neighbor;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::climbable_component::ClimbableComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::VINE_DIRECTION_BITS;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static VINE: BlockDefinition = const_block! {
    identifier: block_id::VINE,
    states: [VINE_DIRECTION_BITS],
    components: [
        ExplosionResistanceComponent { resistance: 0.2 },
        ClimbableComponent { climbable: true },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent { origin: Vec3::new(0.0, 0.9375, 0.0), size: Vec3::new(1.0, 0.0625, 1.0), enabled: false },
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE,
        attachment::VINE,
        neighbor::TRIMS,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 1) || (it["vine_direction_bits"] == 5),
            components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.9375), size: Vec3::new(1.0, 1.0, 0.0625), enabled: false }]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 2) || (it["vine_direction_bits"] == 6),
            components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(0.0625, 1.0, 1.0), enabled: false }]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 3) || (it["vine_direction_bits"] == 7) || (it["vine_direction_bits"] == 9) || (it["vine_direction_bits"] == 10) || (it["vine_direction_bits"] == 11) || (it["vine_direction_bits"] == 13) || (it["vine_direction_bits"] == 14) || (it["vine_direction_bits"] == 15),
            components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 1.0, 1.0), enabled: false }]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 4,
            components: [CollisionBoxComponent { origin: Vec3::new(1.0, 1.0, 1.0), size: Vec3::new(-1.0, -1.0, -1.0), enabled: false }]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 8) || (it["vine_direction_bits"] == 12),
            components: [CollisionBoxComponent { origin: Vec3::new(0.9375, 0.0, 0.0), size: Vec3::new(0.0625, 1.0, 1.0), enabled: false }]
        },
    ],
};
