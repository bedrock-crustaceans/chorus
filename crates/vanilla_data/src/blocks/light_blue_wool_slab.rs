use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::stacking_component::StackingComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_VERTICAL_HALF;
use glam::Vec3;

pub static LIGHT_BLUE_WOOL_SLAB: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_BLUE_WOOL_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        placement::SLAB,
        StackingComponent::doubled(block_id::LIGHT_BLUE_WOOL_DOUBLE_SLAB),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.16 },
        MapColorComponent { r: 102, g: 153, b: 216, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.8),
        TagsComponent::new(&[CowArc::Static("minecraft:is_shears_item_destructible")]),
        SupportComponent::BOTTOM,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::ALL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
    ],
    permutations: permutation_tables::slab::PERMUTATIONS,
};
