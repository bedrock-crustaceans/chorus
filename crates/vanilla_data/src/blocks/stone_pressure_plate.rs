use crate::attachment;
use crate::block_id;
use crate::neighbor;
use crate::signal;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::REDSTONE_SIGNAL;
use glam::Vec3;

pub static STONE_PRESSURE_PLATE: BlockDefinition = const_block! {
    identifier: block_id::STONE_PRESSURE_PLATE,
    states: [REDSTONE_SIGNAL],
    components: [
        ExplosionResistanceComponent { resistance: 0.5 },
        signal::STONE_PRESSURE_PLATE,
        attachment::FLOOR,
        neighbor::NEEDS_SUPPORT,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent { origin: Vec3::new(0.0625, 0.0, 0.0625), size: Vec3::new(0.875, 0.25, 0.875), enabled: false },
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("stone")]),
        SupportComponent::NONE,
    ],
    permutations: [],
};
