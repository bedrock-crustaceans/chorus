use crate::block_id;
use crate::placement;
use crate::survival;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::MINECRAFT_BLOCK_FACE;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static LARGE_AMETHYST_BUD: BlockDefinition = const_block! {
    identifier: block_id::LARGE_AMETHYST_BUD,
    states: [MINECRAFT_BLOCK_FACE],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 1.5 },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        LightEmissionComponent { emission: 4 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.5),
        CollisionBoxComponent::new(Vec3::new(0.1875, 0.6875, 0.1875), Vec3::new(0.625, 0.3125, 0.625)),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.1875, 0.6875, 0.1875), Vec3::new(0.625, 0.3125, 0.625)),
        placement::CRYSTAL_CLUSTER,
        SurvivalComponent::new(survival::CRYSTAL_CLUSTER, Unmet::Break),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "up",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 0.3125, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "north",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.6875), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "south",
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.0), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "west",
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "east",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "east",
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "up",
            components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 0.3125, 0.625))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "south",
            components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.0), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "north",
            components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.1875, 0.6875), Vec3::new(0.625, 0.625, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:block_face"] == "west",
            components: [SelectionBoxComponent::new(Vec3::new(0.6875, 0.1875, 0.1875), Vec3::new(0.3125, 0.625, 0.625))]
        },
    ],
};
