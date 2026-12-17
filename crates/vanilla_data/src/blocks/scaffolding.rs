use crate::block_id;
use crate::permutation_tables;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::scaffolding_component::ScaffoldingComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{BOTTOM, STABILITY, STABILITY_CHECK};
use chorus_core::math::Aabb;
use glam::Vec3;

pub static SCAFFOLDING: BlockDefinition = const_block! {
    identifier: block_id::SCAFFOLDING,
    states: [BOTTOM, STABILITY, STABILITY_CHECK],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        MovementComponent { ascendable: true, hoverable: true, ..MovementComponent::DEFAULT },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 60, destroy_chance: 60 },
        MineableComponent::hardness(0.5),
        CollisionBoxComponent::Dynamic(|context| {
            let cell = Aabb::new(context.position.as_vec3(), context.position.as_vec3() + Vec3::ONE);
            context.entity.is_some_and(|entity| !entity.descending && entity.bounds.rests_on(&cell)).then(|| Aabb::new(Vec3::ZERO, Vec3::ONE))
        }),
        ScaffoldingComponent,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::new(SupportFaces::TOP, support_kind::REFUSES_BUILDABLE),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::scaffolding::PERMUTATIONS,
};
