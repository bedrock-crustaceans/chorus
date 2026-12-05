pub mod decode;

use crate::actor::physics::Physics;
use crate::entity::components::actor_id::ActorIndex;
use crate::entity::components::transform::Transform;
use crate::interaction::profile::vanilla;
use crate::interaction::{AttackContext, AttackRules, BlockReach, validate_attack};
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

fn target_bounds(transform: &Transform, movement: Option<&AuthoritativeMovement>, physics: Option<&Physics>) -> Option<(Vec3, Aabb)> {
    if let Some(movement) = movement {
        let dimensions = movement.state.dimensions;
        let feet = transform.position - Vec3::new(0.0, dimensions.eye_height, 0.0);
        return Some((feet, Aabb::from_feet(feet, dimensions.half_width, dimensions.height)));
    }
    let physics = physics?;
    Some((transform.position, Aabb::from_feet(transform.position, physics.width / 2.0, physics.height)))
}

pub(crate) fn body_bounds(transform: &Transform, movement: Option<&AuthoritativeMovement>, physics: Option<&Physics>, player: bool) -> Option<Aabb> {
    if let Some((_, bounds)) = target_bounds(transform, movement, physics) {
        return Some(bounds);
    }
    player.then(|| {
        let dimensions = ActorSize::default();
        let feet = transform.position - Vec3::new(0.0, dimensions.eye_height, 0.0);
        Aabb::from_feet(feet, dimensions.half_width, dimensions.height)
    })
}

fn accept_attacks(mut requests: MessageReader<AttackRequest>, mut writer: MessageWriter<PlayerAttacked>, index: Res<ActorIndex>) {
    for request in requests.read() {
        match index.by_runtime_id(request.target_runtime_id) {
            Some(target) => {
                writer.write(PlayerAttacked {
                    attacker: request.entity,
                    target,
                    spin_attack: false,
                });
            }
            None => debug!("attack dropped: attacker={:?} unknown target runtime id {}", request.entity, request.target_runtime_id),
        }
    }
}

fn validate_attacks(
    mut requests: MessageReader<AttackRequest>,
    mut writer: MessageWriter<PlayerAttacked>,
    rules: Res<InteractionRules>,
    index: Res<ActorIndex>,
    attackers: Query<(&Transform, &DimensionId, &Gamemode, &AuthoritativeMovement), With<Player>>,
    targets: Query<(&Transform, &DimensionId, Option<&AuthoritativeMovement>, Option<&Physics>)>,
) {
    for request in requests.read() {
        let Ok((attacker, attacker_dimension, gamemode, attacker_movement)) = attackers.get(request.entity) else {
            debug!("attack dropped: attacker={:?} is not a player with authoritative movement", request.entity);
            continue;
        };
        if !gamemode.allows_interaction() {
            debug!("attack rejected: attacker={:?} gamemode={:?} cannot attack", request.entity, gamemode);
            continue;
        }
        let Some(target) = index.by_runtime_id(request.target_runtime_id) else {
            debug!("attack dropped: attacker={:?} unknown target runtime id {}", request.entity, request.target_runtime_id);
            continue;
        };
        if target == request.entity {
            debug!("attack dropped: attacker={:?} targeted itself", request.entity);
            continue;
        }
        let Ok((target_transform, target_dimension, target_movement, physics)) = targets.get(target) else {
            debug!("attack dropped: attacker={:?} target={:?} has no transform", request.entity, target);
            continue;
        };
        if target_dimension != attacker_dimension {
            debug!("attack rejected: attacker={:?} target={:?} is in another dimension", request.entity, target);
            continue;
        }
        let Some((target_position, bounds)) = target_bounds(target_transform, target_movement, physics) else {
            debug!("attack dropped: attacker={:?} target={:?} has no bounds", request.entity, target);
            continue;
        };

        let context = AttackContext {
            player_position: attacker.position - Vec3::new(0.0, attacker_movement.state.dimensions.eye_height, 0.0),
            camera: attacker.position,
            view_direction: view_direction(attacker.rotation),
            click_position: request.click_position,
            creative: *gamemode == Gamemode::Creative,
            target_position,
            target_bounds: bounds,
            target_hitboxes: &[],
            target_pick_radius: 0.0,
        };
        match validate_attack(&rules.attack, &context) {
            Ok(()) => {
                writer.write(PlayerAttacked {
                    attacker: request.entity,
                    target,
                    spin_attack: false,
                });
            }
            Err(reason) => debug!(
                "attack rejected ({reason:?}): attacker={:?} target={:?} distance={:.2} range={:.2} click_offset={:.2} click_range={:.2} creative={}",
                request.entity,
                target,
                context.player_position.distance(target_position),
                if context.creative { rules.attack.creative_range } else { rules.attack.survival_range },
                request.click_position.distance(target_position),
                rules.attack.click_range,
                context.creative,
            ),
        }
    }
}
