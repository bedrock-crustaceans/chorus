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
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::UPPER_BLOCK_BIT;

pub static TALL_GRASS: BlockDefinition = const_block! {
    identifier: block_id::TALL_GRASS,
    states: [UPPER_BLOCK_BIT],
    components: [
        ReplaceableComponent { replaceable: true },
        ExplosionResistanceComponent { resistance: 0.0 },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 60, destroy_chance: 100 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        PlacementFilterComponent::new(placement::VEGETATION).stacking(),
        neighbor::NEEDS_SUPPORT,
        TagsComponent::new(&[CowArc::Static("plant")]),
        SupportComponent::NONE,
    ],
    permutations: [],
};
