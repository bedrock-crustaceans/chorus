use crate::actor::net::{angle, send_to_viewers};
use crate::actor::physics::Physics;
use crate::actor::viewers::{NetworkOffset, Viewers};
use crate::core::config::NetworkConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::MoveActorAbsolutePacket;
use bedrock::protocol::v662::packets::MoveActorDeltaPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::MoveActorAbsoluteData;
use bedrock::protocol::v2193::types::MoveActorDeltaData;
use bevy_ecs::prelude::{Changed, Commands, Component, Entity, Query, Res};
use glam::Vec3;

const MOVE_ON_GROUND: i8 = 1;
const EXPECTED_TICKS_TO_NEXT_UPDATE: u64 = 1;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SentMovement {
    pub position: Vec3,
    pub rotation: [i8; 3],
    pub on_ground: bool,
}

impl SentMovement {
    fn of(transform: &Transform, offset: Option<&NetworkOffset>, physics: Option<&Physics>) -> Self {
        let position = transform.position + Vec3::new(0.0, offset.map_or(0.0, |offset| offset.0), 0.0);
        let yaw = angle(transform.rotation.y);
        Self {
            position,
            rotation: [angle(transform.rotation.x), yaw, yaw],
            on_ground: physics.is_some_and(|physics| physics.on_ground),
        }
    }
}

fn absolute_packet(actor: &ActorId, current: &SentMovement) -> BedrockProtocol {
    BedrockProtocol::MoveActorAbsolutePacket(
        MoveActorAbsolutePacket {
            move_data: MoveActorAbsoluteData {
                actor_runtime_id: ActorRuntimeID(actor.runtime_id),
                header: if current.on_ground { MOVE_ON_GROUND } else { 0 },
                position: (current.position.x, current.position.y, current.position.z),
                rotation_x: current.rotation[0],
                rotation_y: current.rotation[1],
                rotation_y_head: current.rotation[2],
            },
        }
        .into(),
    )
}

fn delta_packet(actor: &ActorId, sent: &SentMovement, current: &SentMovement) -> Option<BedrockProtocol> {
    if sent == current {
        return None;
    }
    let changed = |before: f32, after: f32| (before != after).then_some(after);
    let turned = |index: usize| (sent.rotation[index] != current.rotation[index]).then_some(current.rotation[index]);
    Some(BedrockProtocol::MoveActorDeltaPacket(
        MoveActorDeltaPacket {
            move_data: MoveActorDeltaData {
                actor_runtime_id: ActorRuntimeID(actor.runtime_id),
                position_x: changed(sent.position.x, current.position.x),
                position_y: changed(sent.position.y, current.position.y),
                position_z: changed(sent.position.z, current.position.z),
                rotation_x: turned(0),
                rotation_y: turned(1),
                rotation_y_head: turned(2),
                on_ground: current.on_ground,
                force_move: false,
                force_move_local_entity: false,
                force_completion: false,
                ticks: EXPECTED_TICKS_TO_NEXT_UPDATE,
            },
        }
        .into(),
    ))
}

pub fn movement_packet(actor: &ActorId, sent: Option<&SentMovement>, current: &SentMovement, deltas: bool) -> Option<BedrockProtocol> {
    match sent {
        Some(sent) if deltas => delta_packet(actor, sent, current),
        _ => Some(absolute_packet(actor, current)),
    }
}

type Moved<'a> = (
    Entity,
    &'a ActorId,
    &'a Transform,
    &'a Viewers,
    Option<&'a NetworkOffset>,
    Option<&'a Physics>,
    Option<&'a mut SentMovement>,
);

pub fn broadcast_movement(network: Res<NetworkConfig>, mut moved: Query<Moved, Changed<Transform>>, mut sessions: Query<&mut Session>, mut commands: Commands) {
    for (entity, actor, transform, viewers, offset, physics, sent) in &mut moved {
        let current = SentMovement::of(transform, offset, physics);
        if !viewers.0.is_empty()
            && let Some(packet) = movement_packet(actor, sent.as_deref(), &current, network.movement_deltas)
        {
            send_to_viewers(viewers, &mut sessions, &packet);
        }
        match sent {
            Some(mut sent) => *sent = current,
            None => {
                commands.entity(entity).insert(current);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTOR: ActorId = ActorId { unique_id: 1, runtime_id: 1 };

    fn at(x: f32, y: f32, yaw: i8) -> SentMovement {
        SentMovement {
            position: Vec3::new(x, y, 0.0),
            rotation: [0, yaw, yaw],
            on_ground: true,
        }
    }

    #[test]
    fn a_delta_carries_only_the_fields_that_changed() {
        let Some(BedrockProtocol::MoveActorDeltaPacket(packet)) = movement_packet(&ACTOR, Some(&at(1.0, 2.0, 5)), &at(1.5, 2.0, 9), true) else {
            panic!("a delta packet");
        };
        let data = &packet.move_data;
        assert_eq!((data.position_x, data.position_y, data.position_z), (Some(1.5), None, None));
        assert_eq!((data.rotation_x, data.rotation_y, data.rotation_y_head), (None, Some(9), Some(9)));
        assert!(data.on_ground);
    }

    #[test]
    fn an_unchanged_actor_sends_no_delta() {
        assert!(movement_packet(&ACTOR, Some(&at(1.0, 2.0, 5)), &at(1.0, 2.0, 5), true).is_none());
    }

    #[test]
    fn the_first_update_and_disabled_deltas_send_the_absolute_position() {
        assert!(matches!(movement_packet(&ACTOR, None, &at(1.0, 2.0, 5), true), Some(BedrockProtocol::MoveActorAbsolutePacket(_))));
        assert!(matches!(
            movement_packet(&ACTOR, Some(&at(1.0, 2.0, 5)), &at(1.5, 2.0, 5), false),
            Some(BedrockProtocol::MoveActorAbsolutePacket(_))
        ));
    }
}
