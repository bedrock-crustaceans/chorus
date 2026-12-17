use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::{CAULDRON_LIQUID, FILL_LEVEL};
use chorus_block::{const_block, const_permutation};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static CAULDRON: BlockDefinition = const_block! {
    identifier: block_id::CAULDRON,
    states: [CAULDRON_LIQUID, FILL_LEVEL],
    components: [
        BlockEntityComponent::movable("Cauldron"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 2.0 },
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
        TagsComponent::new(&[CowArc::Static("metal"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE.with(BlockFace::Up, SupportFace::Outer),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["cauldron_liquid"] == "lava",
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
