use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::MOISTURIZED_AMOUNT;
use glam::Vec3;

pub static FARMLAND: BlockDefinition = const_block! {
    identifier: block_id::FARMLAND,
    states: [MOISTURIZED_AMOUNT],
    components: [
        ExplosionResistanceComponent { resistance: 0.6 },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9375, 1.0)),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.6),
        SupportComponent::ALL,
    ],
    permutations: [],
};
