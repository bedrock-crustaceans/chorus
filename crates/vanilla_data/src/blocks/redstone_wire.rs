use crate::block_id;
use crate::neighbor;
use crate::signal;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::SurvivalComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{REDSTONE_EAST, REDSTONE_NORTH, REDSTONE_SIGNAL, REDSTONE_SOUTH, REDSTONE_WEST};

pub static REDSTONE_WIRE: BlockDefinition = const_block! {
    identifier: block_id::REDSTONE_WIRE,
    states: [REDSTONE_SIGNAL, REDSTONE_EAST, REDSTONE_NORTH, REDSTONE_SOUTH, REDSTONE_WEST],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        PlacedByItemComponent { item: "minecraft:redstone" },
        signal::WIRE,
        SurvivalComponent::new(survival::FLOOR),
        neighbor::NEEDS_SUPPORT,
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
    ],
    permutations: [],
};
