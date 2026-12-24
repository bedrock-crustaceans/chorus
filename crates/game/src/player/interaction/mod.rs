pub mod decode;

use crate::actor::physics::Physics;
use crate::entity::components::actor_id::ActorIndex;
use crate::entity::components::transform::Transform;
use crate::interaction::profile::vanilla;
use crate::interaction::{AttackContext, AttackReject, AttackRules, BlockReach, validate_attack};
use crate::level::DimensionId;
use crate::math::Aabb;
use crate::movement::ActorSize;
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::movement::AuthoritativeMovement;
use crate::player::server_auth::ServerAuthConfig;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::schedule::{PlayerStage, Players};
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use tracing::debug;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InteractionStage {
    Validate,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct AttackRequest {
    pub entity: Entity,
    pub target_runtime_id: u64,
    pub click_position: Vec3,
    pub sequence: u64,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct AttackAttempt {
    #[event_target]
    pub attacker: Entity,
    pub target: Entity,
    pub spin_attack: bool,
    /// Where the client clicked. A spin attack has no click.
    pub click_position: Option<Vec3>,
    /// The packet that asked for the attack. The server starts spin attacks itself.
    pub sequence: Option<u64>,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(AttackAttempt);

impl AttackAttempt {
    pub fn click(request: &AttackRequest, target: Entity) -> Self {
        Self {
            attacker: request.entity,
            target,
            spin_attack: false,
            click_position: Some(request.click_position),
            sequence: Some(request.sequence),
            cancelled: None,
        }
    }

    pub fn spin(attacker: Entity, target: Entity) -> Self {
        Self {
            attacker,
            target,
            spin_attack: true,
            click_position: None,
            sequence: None,
            cancelled: None,
        }
    }

    /// Asks every observer and reports the attack unless one of them cancels it. Returns whether it goes ahead.
    pub fn run(mut self, world: &mut World) -> bool {
        world.trigger_ref(&mut self);
        match self.cancelled {
            None => {
                world.write_message(PlayerAttacked {
                    attacker: self.attacker,
                    target: self.target,
                    spin_attack: self.spin_attack,
                });
                return true;
            }
            Some(Some(text)) => {
                world.write_message(crate::chat::PlayerTextRequest { entity: self.attacker, text });
            }
            Some(None) => {}
        }
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackRejectReason {
    AttackerUnavailable,
    Gamemode,
    UnknownTarget,
    SelfTarget,
    TargetUnavailable,
    Dimension,
    ClickTooFar,
    OutOfRange,
    OutOfView,
    OutOfReach,
    Cooldown,
}

impl From<AttackReject> for AttackRejectReason {
    fn from(reason: AttackReject) -> Self {
        match reason {
            AttackReject::ClickTooFar => Self::ClickTooFar,
            AttackReject::OutOfRange => Self::OutOfRange,
            AttackReject::OutOfView => Self::OutOfView,
        }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackRejected {
    pub attacker: Entity,
    pub target: Option<Entity>,
    pub reason: AttackRejectReason,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerAttacked {
    pub attacker: Entity,
    pub target: Entity,
    pub spin_attack: bool,
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct InteractionRules {
    pub attack: AttackRules,
    pub block_reach: BlockReach,
}

impl Default for InteractionRules {
    fn default() -> Self {
        Self {
            attack: vanilla::attack_rules(),
            block_reach: vanilla::block_reach(),
        }
    }
}

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InteractionRules>()
            .add_message::<AttackRequest>()
            .add_message::<PlayerAttacked>()
            .add_message::<AttackRejected>()
            .configure_sets(Players, InteractionStage::Validate.in_set(PlayerStage::Request))
            .add_systems(
                Players,
                (validate_attacks.run_if(interaction_enabled), accept_attacks.run_if(|config: Res<ServerAuthConfig>| !config.interaction)).in_set(InteractionStage::Validate),
            )
            .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .add_systems(crate::schedule::Receive, decode::decode_attack_requests.in_set(crate::schedule::ReceiveStage::Decode));
    }
}

pub fn interaction_enabled(config: Res<ServerAuthConfig>) -> bool {
    config.interaction
}

pub fn view_direction(rotation: glam::Vec2) -> Vec3 {
    let (pitch, yaw) = (rotation.x.to_radians(), rotation.y.to_radians());
    Vec3::new(-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos())
}

fn target_bounds(transform: &Transform, movement: Option<&AuthoritativeMovement>, physics: Option<&Physics>) -> Option<Aabb> {
    if let Some(movement) = movement {
        let dimensions = movement.state.dimensions;
        let feet = transform.position - Vec3::new(0.0, dimensions.eye_height, 0.0);
        return Some(Aabb::from_feet(feet, dimensions.half_width, dimensions.height));
    }
    let physics = physics?;
    Some(Aabb::from_feet(transform.position, physics.width / 2.0, physics.height))
}

pub(crate) fn body_bounds(transform: &Transform, movement: Option<&AuthoritativeMovement>, physics: Option<&Physics>, player: bool) -> Option<Aabb> {
    if let Some(bounds) = target_bounds(transform, movement, physics) {
        return Some(bounds);
    }
    player.then(|| {
        let dimensions = ActorSize::default();
        let feet = transform.position - Vec3::new(0.0, dimensions.eye_height, 0.0);
        Aabb::from_feet(feet, dimensions.half_width, dimensions.height)
    })
}

fn attempt_attack(commands: &mut Commands, request: &AttackRequest, target: Entity) {
    let attempt = AttackAttempt::click(request, target);
    commands.queue(move |world: &mut World| {
        attempt.run(world);
    });
}

fn accept_attacks(mut requests: MessageReader<AttackRequest>, mut commands: Commands, mut rejected: MessageWriter<AttackRejected>, index: Res<ActorIndex>) {
    for request in requests.read() {
        match index.by_runtime_id(request.target_runtime_id) {
            Some(target) => attempt_attack(&mut commands, request, target),
            None => {
                debug!("attack dropped: attacker={:?} unknown target runtime id {}", request.entity, request.target_runtime_id);
                rejected.write(AttackRejected {
                    attacker: request.entity,
                    target: None,
                    reason: AttackRejectReason::UnknownTarget,
                });
            }
        }
    }
}

fn validate_attacks(
    mut requests: MessageReader<AttackRequest>,
    mut commands: Commands,
    mut rejected: MessageWriter<AttackRejected>,
    rules: Res<InteractionRules>,
    index: Res<ActorIndex>,
    attackers: Query<(&Transform, &DimensionId, &Gamemode, &AuthoritativeMovement), With<Player>>,
    targets: Query<(&Transform, &DimensionId, Option<&AuthoritativeMovement>, Option<&Physics>)>,
) {
    for request in requests.read() {
        let mut reject = |target: Option<Entity>, reason: AttackRejectReason| {
            rejected.write(AttackRejected {
                attacker: request.entity,
                target,
                reason,
            });
        };
        let Ok((attacker, attacker_dimension, gamemode, _)) = attackers.get(request.entity) else {
            debug!("attack dropped: attacker={:?} is not a player with authoritative movement", request.entity);
            reject(index.by_runtime_id(request.target_runtime_id), AttackRejectReason::AttackerUnavailable);
            continue;
        };
        if !gamemode.allows_interaction() {
            debug!("attack rejected: attacker={:?} gamemode={:?} cannot attack", request.entity, gamemode);
            reject(index.by_runtime_id(request.target_runtime_id), AttackRejectReason::Gamemode);
            continue;
        }
        let Some(target) = index.by_runtime_id(request.target_runtime_id) else {
            debug!("attack dropped: attacker={:?} unknown target runtime id {}", request.entity, request.target_runtime_id);
            reject(None, AttackRejectReason::UnknownTarget);
            continue;
        };
        if target == request.entity {
            debug!("attack dropped: attacker={:?} targeted itself", request.entity);
            reject(Some(target), AttackRejectReason::SelfTarget);
            continue;
        }
        let Ok((target_transform, target_dimension, target_movement, physics)) = targets.get(target) else {
            debug!("attack dropped: attacker={:?} target={:?} has no transform", request.entity, target);
            reject(Some(target), AttackRejectReason::TargetUnavailable);
            continue;
        };
        if target_dimension != attacker_dimension {
            debug!("attack rejected: attacker={:?} target={:?} is in another dimension", request.entity, target);
            reject(Some(target), AttackRejectReason::Dimension);
            continue;
        }
        let Some(bounds) = target_bounds(target_transform, target_movement, physics) else {
            debug!("attack dropped: attacker={:?} target={:?} has no bounds", request.entity, target);
            reject(Some(target), AttackRejectReason::TargetUnavailable);
            continue;
        };

        let context = AttackContext {
            player_position: attacker.position,
            camera: attacker.position,
            view_direction: view_direction(attacker.rotation),
            click_position: request.click_position,
            creative: *gamemode == Gamemode::Creative,
            target_position: target_transform.position,
            target_bounds: bounds,
            target_hitboxes: &[],
            target_pick_radius: 0.0,
        };
        match validate_attack(&rules.attack, &context) {
            Ok(()) => attempt_attack(&mut commands, request, target),
            Err(reason) => {
                debug!(
                    "attack rejected ({reason:?}): attacker={:?} target={:?} distance={:.2} range={:.2} click_distance={:.2} click_range={:.2} creative={}",
                    request.entity,
                    target,
                    context.player_position.distance(context.target_position),
                    if context.creative { rules.attack.creative_pick_range } else { rules.attack.survival_pick_range },
                    request.click_position.distance(context.player_position),
                    rules.attack.click_range,
                    context.creative,
                );
                reject(Some(target), reason.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::components::actor_id::ActorId;
    use crate::player::movement::input_queue::InputQueue;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;

    const ATTACKER: u64 = 1;
    const TARGET: u64 = 2;
    const AHEAD: Vec3 = Vec3::new(0.0, 1.62, 2.0);

    #[derive(Resource, Default)]
    struct Attempts(Vec<(Entity, Entity, Vec3, u64)>);

    fn movement() -> AuthoritativeMovement {
        AuthoritativeMovement::new(Vec3::ZERO, InputQueue::new(4, 4))
    }

    fn world() -> World {
        let mut world = World::new();
        world.init_resource::<ActorIndex>();
        world.init_resource::<InteractionRules>();
        world.init_resource::<Attempts>();
        world.init_resource::<Messages<AttackRequest>>();
        world.init_resource::<Messages<PlayerAttacked>>();
        world.init_resource::<Messages<AttackRejected>>();
        world.add_observer(ActorIndex::track_actor_added);
        world.add_observer(|attempt: On<AttackAttempt>, mut attempts: ResMut<Attempts>| {
            attempts.0.push((attempt.attacker, attempt.target, attempt.click_position.unwrap(), attempt.sequence.unwrap()));
        });
        world
    }

    fn actor(world: &mut World, runtime_id: u64, position: Vec3) -> Entity {
        let id = ActorId {
            unique_id: runtime_id as i64,
            runtime_id,
        };
        world.spawn((id, Transform::at(position), DimensionId(0), movement())).id()
    }

    fn attacker(world: &mut World) -> Entity {
        let entity = actor(world, ATTACKER, Vec3::new(0.0, 1.62, 0.0));
        world.entity_mut(entity).insert((Player, Gamemode::Survival));
        entity
    }

    fn request(entity: Entity, target_runtime_id: u64) -> AttackRequest {
        AttackRequest {
            entity,
            target_runtime_id,
            click_position: Vec3::new(0.0, 1.0, 2.0),
            sequence: 7,
        }
    }

    fn outcome(world: &mut World, request: AttackRequest, validate: bool) -> (Vec<Entity>, Vec<AttackRejected>) {
        world.write_message(request);
        if validate {
            world.run_system_once(validate_attacks).expect("validates");
        } else {
            world.run_system_once(accept_attacks).expect("accepts");
        }
        world.resource_mut::<Messages<AttackRequest>>().clear();
        let attacked = world.resource_mut::<Messages<PlayerAttacked>>().drain().map(|attack| attack.target).collect();
        let rejected = world.resource_mut::<Messages<AttackRejected>>().drain().collect();
        (attacked, rejected)
    }

    #[test]
    fn a_valid_attack_is_attempted_and_then_reported_on_both_paths() {
        let mut world = world();
        let attacker = attacker(&mut world);
        let target = actor(&mut world, TARGET, AHEAD);
        for validate in [true, false] {
            assert_eq!(outcome(&mut world, request(attacker, TARGET), validate), (vec![target], Vec::new()));
        }
        let attempt = (attacker, target, Vec3::new(0.0, 1.0, 2.0), 7);
        assert_eq!(world.resource::<Attempts>().0, vec![attempt, attempt]);
    }

    #[test]
    fn a_cancelled_attempt_reports_no_attack_and_no_rejection_on_both_paths() {
        let mut world = world();
        world.add_observer(|mut attempt: On<AttackAttempt>| attempt.cancel());
        let attacker = attacker(&mut world);
        actor(&mut world, TARGET, AHEAD);
        for validate in [true, false] {
            assert_eq!(outcome(&mut world, request(attacker, TARGET), validate), (Vec::new(), Vec::new()));
        }
    }

    fn assert_rejected(world: &mut World, request: AttackRequest, target: Option<Entity>, reason: AttackRejectReason) {
        let rejection = AttackRejected {
            attacker: request.entity,
            target,
            reason,
        };
        assert_eq!(outcome(world, request, true), (Vec::new(), vec![rejection]));
        assert!(world.resource::<Attempts>().0.is_empty());
    }

    #[test]
    fn every_validation_rejection_is_reported_with_its_reason() {
        let mut world = world();
        let attacker = attacker(&mut world);
        let target = actor(&mut world, TARGET, AHEAD);
        assert_rejected(&mut world, request(target, ATTACKER), Some(attacker), AttackRejectReason::AttackerUnavailable);
        assert_rejected(&mut world, request(attacker, 99), None, AttackRejectReason::UnknownTarget);
        assert_rejected(&mut world, request(attacker, ATTACKER), Some(attacker), AttackRejectReason::SelfTarget);

        let far_click = AttackRequest {
            click_position: Vec3::new(0.0, 1.0, 40.0),
            ..request(attacker, TARGET)
        };
        assert_rejected(&mut world, far_click, Some(target), AttackRejectReason::ClickTooFar);

        world.get_mut::<Transform>(target).unwrap().position = Vec3::new(0.0, 1.62, 40.0);
        assert_rejected(&mut world, request(attacker, TARGET), Some(target), AttackRejectReason::OutOfRange);

        world.get_mut::<Transform>(target).unwrap().position = Vec3::new(0.0, 1.62, -2.0);
        world.get_mut::<AuthoritativeMovement>(target).unwrap().state.dimensions.half_width = 0.1;
        assert_rejected(&mut world, request(attacker, TARGET), Some(target), AttackRejectReason::OutOfView);

        world.entity_mut(target).insert(DimensionId(1));
        assert_rejected(&mut world, request(attacker, TARGET), Some(target), AttackRejectReason::Dimension);

        world.entity_mut(target).insert(DimensionId(0)).remove::<AuthoritativeMovement>();
        assert_rejected(&mut world, request(attacker, TARGET), Some(target), AttackRejectReason::TargetUnavailable);

        world.entity_mut(attacker).insert(Gamemode::Spectator);
        assert_rejected(&mut world, request(attacker, TARGET), Some(target), AttackRejectReason::Gamemode);
    }

    #[test]
    fn an_unknown_target_is_reported_when_attacks_are_accepted_unchecked() {
        let mut world = world();
        let attacker = attacker(&mut world);
        let rejection = AttackRejected {
            attacker,
            target: None,
            reason: AttackRejectReason::UnknownTarget,
        };
        assert_eq!(outcome(&mut world, request(attacker, 99), false), (Vec::new(), vec![rejection]));
    }
}
