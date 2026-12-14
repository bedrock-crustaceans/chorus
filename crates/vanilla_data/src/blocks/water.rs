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
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::LIQUID_DEPTH;
use chorus_block::tick::TickComponent;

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
        BucketComponent::new("minecraft:bucket", "minecraft:water_bucket", "bucket.fill_water", "bucket.empty_water", true, true),
        InternalFrictionComponent { internal_friction: 0.5 },
        LightDampeningComponent { dampening: 2 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        TagsComponent::new(&[CowArc::Static("water")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: permutation_tables::liquid::PERMUTATIONS,
};
