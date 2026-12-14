use crate::block_id;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static WAXED_OXIDIZED_COPPER_GRATE: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_GRATE,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        SolidComponent { solid: true },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 22, g: 126, b: 134, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        MoveableComponent { movement: Movement::Both, sticky: false },
        CollisionBoxComponent::enabled(true),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("minecraft:stone_tier_destructible"), CowArc::Static("stone_pick_diggable")]),
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
