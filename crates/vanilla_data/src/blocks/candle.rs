use crate::block_id;
use crate::permutation_tables;
use crate::stacking;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{CANDLES, LIT};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static CANDLE: BlockDefinition = const_block! {
    identifier: block_id::CANDLE,
    states: [CANDLES, LIT],
    components: [
        stacking::CANDLES,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.1 },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::CONTAINS_WATER,
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.4375), Vec3::new(0.125, 0.375, 0.125)),
    ],
    permutations: permutation_tables::candle::PERMUTATIONS,
};
