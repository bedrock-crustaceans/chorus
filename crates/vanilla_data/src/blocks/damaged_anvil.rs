use crate::block_id;
use crate::neighbor;
use crate::permutation_tables;
use crate::tick::liquid;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;
use chorus_block::tick::{FallingTick, TickComponent};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static DAMAGED_ANVIL: BlockDefinition = const_block! {
    identifier: block_id::DAMAGED_ANVIL,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        GravityComponent,
        neighbor::FALLS,
        TickComponent::new(2, &FallingTick),
        ExplosionResistanceComponent { resistance: 1200.0 },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        WindowComponent { window: window_kind::ANVIL, opening: None },
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 1.0)),
    ],
    permutations: permutation_tables::anvil::PERMUTATIONS,
};
