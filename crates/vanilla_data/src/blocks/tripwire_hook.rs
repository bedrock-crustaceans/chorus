use crate::block_id;
use crate::signal;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::const_permutation;
use chorus_block::state::common::{ATTACHED_BIT, DIRECTION, POWERED_BIT};
use chorus_core::math::enums::block_face::BlockFace;

pub static TRIPWIRE_HOOK: BlockDefinition = const_block! {
    identifier: block_id::TRIPWIRE_HOOK,
    states: [ATTACHED_BIT, DIRECTION, POWERED_BIT],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        signal::TRIPWIRE_HOOK,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        LightDampeningComponent { dampening: 0 },
        CollisionBoxComponent::enabled(false),
        SupportComponent::NONE,
        ConnectionComponent::TRIP_WIRE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::NONE.with(BlockFace::South)),
    ],
    permutations: [
        const_permutation! {
        condition: |it| (it["attached_bit"] == false && it["direction"] == 1 && it["powered_bit"] == false) || (it["attached_bit"] == false && it["direction"] == 1 && it["powered_bit"] == true) || (it["attached_bit"] == true && it["direction"] == 1 && it["powered_bit"] == false) || (it["attached_bit"] == true && it["direction"] == 1 && it["powered_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::NONE.with(BlockFace::West))]
    },
        const_permutation! {
        condition: |it| (it["attached_bit"] == false && it["direction"] == 2 && it["powered_bit"] == false) || (it["attached_bit"] == false && it["direction"] == 2 && it["powered_bit"] == true) || (it["attached_bit"] == true && it["direction"] == 2 && it["powered_bit"] == false) || (it["attached_bit"] == true && it["direction"] == 2 && it["powered_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::NONE.with(BlockFace::North))]
    },
        const_permutation! {
        condition: |it| (it["attached_bit"] == false && it["direction"] == 3 && it["powered_bit"] == false) || (it["attached_bit"] == false && it["direction"] == 3 && it["powered_bit"] == true) || (it["attached_bit"] == true && it["direction"] == 3 && it["powered_bit"] == false) || (it["attached_bit"] == true && it["direction"] == 3 && it["powered_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::NONE.with(BlockFace::East))]
    },
    ],
};
