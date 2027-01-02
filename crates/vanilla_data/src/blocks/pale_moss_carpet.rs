use crate::block_id;
use crate::shape;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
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
use chorus_block::state::common::{PALE_MOSS_CARPET_SIDE_EAST, PALE_MOSS_CARPET_SIDE_NORTH, PALE_MOSS_CARPET_SIDE_SOUTH, PALE_MOSS_CARPET_SIDE_WEST, UPPER_BLOCK_BIT};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static PALE_MOSS_CARPET: BlockDefinition = const_block! {
    identifier: block_id::PALE_MOSS_CARPET,
    states: [PALE_MOSS_CARPET_SIDE_EAST, PALE_MOSS_CARPET_SIDE_NORTH, PALE_MOSS_CARPET_SIDE_SOUTH, PALE_MOSS_CARPET_SIDE_WEST, UPPER_BLOCK_BIT],
    components: [
        shape::PALE_MOSS,
        UpdateComponent::Delayed(1),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.1 },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        TagsComponent::new(&[CowArc::Static("minecraft:is_hoe_item_destructible")]),
        SurvivalComponent::new(survival::PALE_MOSS_CARPET, Unmet::Break),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["upper_block_bit"] == true,
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| it["pale_moss_carpet_side_east"] == "none" && it["pale_moss_carpet_side_north"] == "none" && it["pale_moss_carpet_side_south"] == "none" && it["pale_moss_carpet_side_west"] == "none" && it["upper_block_bit"] == true,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0))]
        },
        const_permutation! {
            condition: |it| it["pale_moss_carpet_side_east"] == "none" && it["pale_moss_carpet_side_north"] == "none" && it["pale_moss_carpet_side_south"] == "none" && it["pale_moss_carpet_side_west"] == "none" && it["upper_block_bit"] == false,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0625, 1.0))]
        },
        const_permutation! {
            condition: |it| ((it["pale_moss_carpet_side_east"] == "none" || it["pale_moss_carpet_side_east"] == "short") && (it["pale_moss_carpet_side_north"] == "none" || it["pale_moss_carpet_side_north"] == "short") && (it["pale_moss_carpet_side_south"] == "none" || it["pale_moss_carpet_side_south"] == "short") && it["pale_moss_carpet_side_west"] == "short") || ((it["pale_moss_carpet_side_east"] == "none" || it["pale_moss_carpet_side_east"] == "short") && (it["pale_moss_carpet_side_north"] == "none" || it["pale_moss_carpet_side_north"] == "short") && it["pale_moss_carpet_side_south"] == "short" && it["pale_moss_carpet_side_west"] == "none") || ((it["pale_moss_carpet_side_east"] == "none" || it["pale_moss_carpet_side_east"] == "short") && it["pale_moss_carpet_side_north"] == "short" && it["pale_moss_carpet_side_south"] == "none" && it["pale_moss_carpet_side_west"] == "none") || (it["pale_moss_carpet_side_east"] == "short" && it["pale_moss_carpet_side_north"] == "none" && it["pale_moss_carpet_side_south"] == "none" && it["pale_moss_carpet_side_west"] == "none"),
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.625, 1.0))]
        },
    ],
};
