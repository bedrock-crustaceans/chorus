use crate::block_id;
use crate::placement;
use crate::shape;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::{BIG_DRIPLEAF_HEAD, BIG_DRIPLEAF_TILT, MINECRAFT_CARDINAL_DIRECTION};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static BIG_DRIPLEAF: BlockDefinition = const_block! {
    identifier: block_id::BIG_DRIPLEAF,
    states: [BIG_DRIPLEAF_HEAD, BIG_DRIPLEAF_TILT, MINECRAFT_CARDINAL_DIRECTION],
    components: [
        shape::DRIPLEAF,
        placement::FACING_PLAYER,
        placement::DRIPLEAF_HEAD,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.1 },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 15, destroy_chance: 100 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::BROKEN_BY_WATER_AND_LAVA,
        SurvivalComponent::new(survival::BIG_DRIPLEAF, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9375, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["big_dripleaf_tilt"] == "none") || (it["big_dripleaf_tilt"] == "partial_tilt") || (it["big_dripleaf_tilt"] == "unstable"),
            components: [InternalFrictionComponent { internal_friction: 1.0 }]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == true && (it["big_dripleaf_tilt"] == "none" || it["big_dripleaf_tilt"] == "unstable"),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(1.0, 0.25, 1.0))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == true && it["big_dripleaf_tilt"] == "partial_tilt",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(1.0, 0.125, 1.0))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == false && it["minecraft:cardinal_direction"] == "east",
            components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.3125), Vec3::new(0.375, 1.0, 0.375))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == false && it["minecraft:cardinal_direction"] == "south",
            components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.125), Vec3::new(0.375, 1.0, 0.375))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == false && it["minecraft:cardinal_direction"] == "north",
            components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.5), Vec3::new(0.375, 1.0, 0.375))]
        },
        const_permutation! {
            condition: |it| it["big_dripleaf_head"] == false && it["minecraft:cardinal_direction"] == "west",
            components: [SelectionBoxComponent::new(Vec3::new(0.5, 0.0, 0.3125), Vec3::new(0.375, 1.0, 0.375))]
        },
    ],
};
