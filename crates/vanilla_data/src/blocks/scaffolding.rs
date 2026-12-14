use crate::block_id;
use crate::neighbor;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{BOTTOM, STABILITY, STABILITY_CHECK};
use glam::Vec3;

pub static SCAFFOLDING: BlockDefinition = const_block! {
    identifier: block_id::SCAFFOLDING,
    states: [BOTTOM, STABILITY, STABILITY_CHECK],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        MovementComponent { ascendable: true, hoverable: true, ..MovementComponent::DEFAULT },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 60, destroy_chance: 60 },
        MineableComponent::hardness(0.5),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.875, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        neighbor::SCAFFOLDING,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::TOP,
    ],
    permutations: [],
};
