use crate::entity::components::actor_id::ActorId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::forms::{OpenFormMessage, PendingForms};
use crate::player::{PlayerImpulseMessage, PlayerTeleportMessage};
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

pub fn send_teleports(mut reader: MessageReader<PlayerTeleportMessage>, mut players: Query<(&mut Session, &ActorId)>) {
    for message in reader.read() {
        if let Ok((mut session, actor)) = players.get_mut(message.entity) {
            session.send(teleport_packet(actor, message.eye, message.rotation));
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

pub fn send_impulses(mut reader: MessageReader<PlayerImpulseMessage>, mut players: Query<(&mut Session, &ActorId, Option<&AuthoritativeMovement>)>) {
    for message in reader.read() {
        let Ok((mut session, actor, movement)) = players.get_mut(message.entity) else {
            continue;
        };
        let motion = message.velocity;
        session.send(BedrockProtocol::SetActorMotionPacket(
            SetActorMotionPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                motion: (motion.x, motion.y, motion.z),
                server_tick: movement.map_or(0, |movement| movement.input_tick),
            }
            .into(),
        ));
    }
}
