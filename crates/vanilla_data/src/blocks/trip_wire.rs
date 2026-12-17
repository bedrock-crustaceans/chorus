use crate::block_id;
use crate::permutation_tables;
use crate::signal;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{
    ATTACHED_BIT, DISARMED_BIT, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST, POWERED_BIT, SUSPENDED_BIT,
};
use glam::Vec3;

pub static TRIP_WIRE: BlockDefinition = const_block! {
    identifier: block_id::TRIP_WIRE,
    states: [ATTACHED_BIT, DISARMED_BIT, POWERED_BIT, SUSPENDED_BIT, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        signal::TRIPWIRE,
        signal::reaction::TRIPWIRE,
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        CollisionBoxComponent::Disabled,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SupportComponent::NONE,
        ConnectionComponent::TRIP_WIRE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.09375, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::trip_wire::PERMUTATIONS,
};
