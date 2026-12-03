use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::bucket_component::BucketComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::fluid_component::FluidComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::replaceable_component::ReplaceableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::LIQUID_DEPTH;
use crate::tick::vanilla::liquid;
use crate::tick::{TickComponent, WATER_FLOW};
use glam::Vec3;

pub static WATER: BlockDefinition = const_block! {
    identifier: block_id::WATER,
    states: [LIQUID_DEPTH],
    components: [
        FallDamageComponent { multiplier: 0.0 },
        TickComponent::new(5, &WATER_FLOW),
        FluidComponent { liquid_type: liquid::WATER },
        BucketComponent {
            empty_item: "minecraft:bucket",
            full_item: "minecraft:water_bucket",
            fill_sound: "bucket.fill_water",
            empty_sound: "bucket.empty_water",
            evaporates: true,
        },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.5 },
        LightDampeningComponent { dampening: 2 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.888_888_9, 1.0), enabled: false },
    ],
    permutations: permutation_tables::liquid::PERMUTATIONS,
};
