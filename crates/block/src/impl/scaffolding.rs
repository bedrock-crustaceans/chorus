use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::movement_component::MovementComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{STABILITY, STABILITY_CHECK};
use glam::Vec3;

pub static SCAFFOLDING: BlockDefinition = const_block! {
    identifier: block_id::SCAFFOLDING,
    states: [STABILITY, STABILITY_CHECK],
    components: [
        MovementComponent { ascendable: true, hoverable: true, ..MovementComponent::DEFAULT },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 60, destroy_chance: 60 },
        MineableComponent::hardness(0.5),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.875, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        SupportComponent::TOP,
    ],
    permutations: [],
};
