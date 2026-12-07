use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::{CAULDRON_LIQUID, FILL_LEVEL};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static CAULDRON: BlockDefinition = const_block! {
    identifier: block_id::CAULDRON,
    states: [CAULDRON_LIQUID, FILL_LEVEL],
    components: [
        ExplosionResistanceComponent { resistance: 2.0 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 3 },
        MineableComponent::hardness(2.0),
        CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.3125, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
            CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
        ]),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["cauldron_liquid"] == "lava",
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
