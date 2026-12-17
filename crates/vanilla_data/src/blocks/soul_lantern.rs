use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::HANGING;
use glam::Vec3;

pub static SOUL_LANTERN: BlockDefinition = const_block! {
    identifier: block_id::SOUL_LANTERN,
    states: [HANGING],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 3.5 },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightEmissionComponent { emission: 10 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.5, 0.375)),
        placement::LANTERN,
        SurvivalComponent::new(survival::LANTERN, Unmet::Break),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::lantern::PERMUTATIONS,
};
