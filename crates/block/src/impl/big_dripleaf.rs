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
use crate::placement;
use crate::state::common::{BIG_DRIPLEAF_HEAD, BIG_DRIPLEAF_TILT, MINECRAFT_CARDINAL_DIRECTION};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static BIG_DRIPLEAF: BlockDefinition = const_block! {
    identifier: block_id::BIG_DRIPLEAF,
    states: [BIG_DRIPLEAF_HEAD, BIG_DRIPLEAF_TILT, MINECRAFT_CARDINAL_DIRECTION],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 15, destroy_chance: 100 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        PlacementFilterComponent::new(placement::BIG_DRIPLEAF),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["big_dripleaf_tilt"] == "none") || (it["big_dripleaf_tilt"] == "partial_tilt") || (it["big_dripleaf_tilt"] == "unstable"),
            components: [InternalFrictionComponent { internal_friction: 1.0 }]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == true && (it["big_dripleaf_tilt"] == "none" || it["big_dripleaf_tilt"] == "unstable"),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(1.0, 0.25, 1.0))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == true && it["big_dripleaf_tilt"] == "partial_tilt",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(1.0, 0.125, 1.0))]
        },
    ],
};
