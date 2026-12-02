use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{CAULDRON_LIQUID, FILL_LEVEL};
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static CAULDRON: BlockDefinition = const_block! {
    identifier: block_id::CAULDRON,
    states: [CAULDRON_LIQUID, FILL_LEVEL],
    components: [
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
