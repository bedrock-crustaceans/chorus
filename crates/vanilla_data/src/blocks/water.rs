use crate::block_id;
use crate::neighbor;
use crate::permutation_tables;
use crate::tick::WATER_FLOW;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bucket_component::BucketComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fall_damage_component::FallDamageComponent;
use chorus_block::component::fluid_component::FluidComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::LIQUID_DEPTH;
use chorus_block::tick::TickComponent;
use glam::Vec3;

pub static WATER: BlockDefinition = const_block! {
    identifier: block_id::WATER,
    states: [LIQUID_DEPTH],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        ExplosionResistanceComponent { resistance: 100.0 },
        FallDamageComponent { multiplier: 0.0 },
        TickComponent::new(5, &WATER_FLOW),
        neighbor::FLUID,
        FluidComponent { liquid_type: liquid::WATER },
        BucketComponent {
            empty_item: "minecraft:bucket",
            full_item: "minecraft:water_bucket",
            fill_sound: "bucket.fill_water",
            empty_sound: "bucket.empty_water",
            evaporates: true,
        },
        InternalFrictionComponent { internal_friction: 0.5 },
        LightDampeningComponent { dampening: 2 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::disabled(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.888_888_9, 1.0)),
        TagsComponent::new(&[CowArc::Static("water")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
    ],
    permutations: permutation_tables::liquid::PERMUTATIONS,
};
