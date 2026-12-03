use crate::entity::components::actor_id::ActorId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::PendingTeleport;
use crate::player::forms::{OpenFormMessage, PendingForms};
use crate::server_auth::movement::AuthoritativeMovement;
use bedrock::protocol::v662::packets::{ModalFormRequestPacket, SetActorMotionPacket};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v2168::enums::PlayerPositionMode;
use bedrock::protocol::v2168::packets::MovePlayerPacket;
use bedrock::protocol::v2168::types::MovePlayerTeleportData;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;
use glam::{Vec2, Vec3};

pub fn teleport_packet(actor: &ActorId, eye: Vec3, rotation: Vec2) -> BedrockProtocol {
    BedrockProtocol::MovePlayerPacket(
        MovePlayerPacket {
            player_runtime_id: ActorRuntimeID(actor.runtime_id),
            position: (eye.x, eye.y, eye.z),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            position_mode: PlayerPositionMode::Teleport,
            on_ground: false,
            riding_runtime_id: ActorRuntimeID(0),
            teleport_data: Some(MovePlayerTeleportData {
                teleportation_cause: 0,
                source_actor_type: 0,
            }),
            tick: 0,
        }
        .into(),
    )
}

pub fn send_teleports(mut players: Query<(&mut Session, &ActorId, &mut PendingTeleport)>) {
    for (mut session, actor, mut pending) in &mut players {
        for teleport in pending.drain_outgoing() {
            session.send(teleport_packet(actor, teleport.eye, teleport.rotation));
        }
    }
}

pub fn send_form_requests(mut reader: MessageReader<OpenFormMessage>, mut players: Query<(&mut PendingForms, &mut Session)>) {
    for message in reader.read() {
        let Ok((mut forms, mut session)) = players.get_mut(message.entity) else {
            continue;
        };
        let Some((form_id, form_ui_json)) = forms.open(&message.form, message.context.clone()) else {
            continue;
        };
        session.send(BedrockProtocol::ModalFormRequestPacket(ModalFormRequestPacket { form_id, form_ui_json }.into()));
    }
}

pub fn send_motion(mut players: Query<(&mut Session, &ActorId, &mut AuthoritativeMovement)>) {
    for (mut session, actor, mut movement) in &mut players {
        for (input_tick, motion) in movement.motion.drain() {
            session.send(BedrockProtocol::SetActorMotionPacket(
                SetActorMotionPacket {
                    target_runtime_id: ActorRuntimeID(actor.runtime_id),
                    motion: (motion.x, motion.y, motion.z),
                    server_tick: input_tick,
                }
                .into(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::query::Actor;
    use crate::core::config::NetworkLimitsConfig;
    use crate::entity::components::transform::Transform;
    use crate::network::session::login::LoginConfig;
    use crate::network::session::state::SessionState;
    use crate::network::transport::SessionId;
    use crate::server_auth::movement::input_queue::InputQueue;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::{MessageWriter, Messages};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use std::sync::Arc;

    fn spawn_player(world: &mut World) -> Entity {
        world.init_resource::<Messages<crate::network::session::state::SessionStateChangedMessage>>();
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("player"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let movement = AuthoritativeMovement::new(Vec3::ZERO, InputQueue::new(4, 4));
        let player = world.spawn((session, ActorId { unique_id: 1, runtime_id: 1 }, Transform::default(), movement)).id();
        world
            .run_system_once(
                |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChangedMessage>| {
                    for mut session in &mut sessions {
                        session.set_state(SessionState::Play, &mut writer);
                    }
                },
            )
            .unwrap();
        player
    }

    fn push(world: &mut World, entity: Entity, delta: Vec3) {
        world.run_system_once(move |mut bodies: Query<Actor>| bodies.get_mut(entity).unwrap().push(delta)).unwrap();
    }

    fn motions(world: &World, player: Entity) -> Vec<(u64, (f32, f32, f32))> {
        world
            .get::<Session>(player)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::SetActorMotionPacket(packet) => Some((packet.server_tick, packet.motion)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn two_knockbacks_in_one_tick_are_one_packet_with_the_composed_motion() {
        let mut world = World::new();
        let player = spawn_player(&mut world);
        world.get_mut::<AuthoritativeMovement>(player).unwrap().input_tick = 5;
        push(&mut world, player, Vec3::new(1.0, 0.0, 0.0));
        push(&mut world, player, Vec3::new(0.0, 2.0, 0.0));
        world.run_system_once(send_motion).unwrap();
        assert_eq!(motions(&world, player), vec![(5, (1.0, 2.0, 0.0))]);
    }

    #[test]
    fn knockbacks_either_side_of_a_movement_step_are_two_packets_with_their_own_ticks() {
        let mut world = World::new();
        let player = spawn_player(&mut world);
        world.get_mut::<AuthoritativeMovement>(player).unwrap().input_tick = 5;
        push(&mut world, player, Vec3::new(1.0, 0.0, 0.0));
        world.get_mut::<AuthoritativeMovement>(player).unwrap().input_tick = 6;
        push(&mut world, player, Vec3::new(0.0, 2.0, 0.0));
        world.run_system_once(send_motion).unwrap();
        assert_eq!(motions(&world, player), vec![(5, (1.0, 0.0, 0.0)), (6, (1.0, 2.0, 0.0))]);
        world.run_system_once(send_motion).unwrap();
        assert_eq!(motions(&world, player).len(), 2);
    }
}
