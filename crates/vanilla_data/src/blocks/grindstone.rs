use crate::block_id;
use crate::placement;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::{ATTACHMENT, DIRECTION};
use chorus_block::{const_block, const_permutation};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static GRINDSTONE: BlockDefinition = const_block! {
    identifier: block_id::GRINDSTONE,
    states: [ATTACHMENT, DIRECTION],
    components: [
        placement::GRINDSTONE,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.0),
        CollisionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75)),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["attachment"] == "side" && (it["direction"] == 0 || it["direction"] == 2),
            components: [CollisionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.75, 1.0))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && (it["direction"] == 1 || it["direction"] == 3),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.75, 0.75))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "hanging",
            components: [SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner)]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "standing",
            components: [SupportComponent::NONE.with(BlockFace::Up, SupportFace::Inner)]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && (it["direction"] == 1 || it["direction"] == 3),
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.75, 0.75))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && (it["direction"] == 0 || it["direction"] == 2),
            components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.75, 1.0))]
        },
    ],
};
