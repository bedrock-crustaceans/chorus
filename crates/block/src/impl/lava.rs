use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::bucket_component::BucketComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::fluid_component::FluidComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::replaceable_component::ReplaceableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::LIQUID_DEPTH;
use crate::tick::vanilla::liquid;
use crate::tick::{LAVA_FLOW, TickComponent};
use glam::Vec3;

pub static LAVA: BlockDefinition = const_block! {
    identifier: block_id::LAVA,
    states: [LIQUID_DEPTH],
    components: [
        TickComponent::new(30, &LAVA_FLOW),
        FluidComponent { liquid_type: liquid::LAVA },
        BucketComponent {
            empty_item: "minecraft:bucket",
            full_item: "minecraft:lava_bucket",
            fill_sound: "bucket.fill_lava",
            empty_sound: "bucket.empty_lava",
            evaporates: false,
        },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.3 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 2 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.888_888_9, 1.0), enabled: false },
    ],
    permutations: permutation_tables::liquid::PERMUTATIONS,
};
