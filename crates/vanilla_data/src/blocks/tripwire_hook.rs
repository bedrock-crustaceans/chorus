use crate::block_id;
use crate::placement;
use crate::signal;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::const_permutation;
use chorus_block::state::common::{ATTACHED_BIT, DIRECTION, POWERED_BIT};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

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
        signal::reaction::TRIPWIRE_HOOK,
        placement::TRIPWIRE_HOOK,
        SurvivalComponent::new(survival::TRIPWIRE_HOOK, Unmet::Break),
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        LightDampeningComponent { dampening: 0 },
        CollisionBoxComponent::Disabled,
        SupportComponent::NONE,
        ConnectionComponent::TRIP_WIRE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::TRIP_WIRE]), ConnectionFaces::NONE.with(BlockFace::South)),
        SelectionBoxComponent::new(Vec3::new(0.375, 0.0625, 0.0), Vec3::new(0.25, 0.5, 0.375)),
        UpdateComponent::Instant,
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
        const_permutation! {
            condition: |it| it["direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0625, 0.375), Vec3::new(0.375, 0.5, 0.25))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0625, 0.625), Vec3::new(0.25, 0.5, 0.375))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.625, 0.0625, 0.375), Vec3::new(0.375, 0.5, 0.25))]
        },
    ],
};
