use crate::command::permission::CommandPermission;
use crate::entity::components::actor_id::ActorId;
use crate::movement::{InputFlags, MovementAttributes, MovementInput, ReportedState, StatusFlags};
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::movement::elytra_equipped;
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::{AuthoritativeMovement, ClientReportMessage, ClientResyncMessage, MovementCorrectionMessage, MovementInputMessage, MovementKickMessage};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bedrock::protocol::v827::enums::PredictionType;
use bedrock::protocol::v827::packets::CorrectPlayerMovePredictionPacket;
use bedrock::protocol::v2168::enums::{ActorFlags, PlayerAuthInputData};
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};

const MODE_FLAGS: [ActorFlags; 6] = [
    ActorFlags::HasGravity,
    ActorFlags::Breathing,
    ActorFlags::CanWalk,
    ActorFlags::CanClimb,
    ActorFlags::HasCollision,
    ActorFlags::Silent,
];

fn bit(flag: ActorFlags) -> u128 {
    1u128 << flag as u32
}

fn mode_flag_mask() -> u128 {
    MODE_FLAGS.into_iter().fold(0, |bits, flag| bits | bit(flag))
}

fn status_from_flags(flags: u128) -> StatusFlags {
    let has = |flag: ActorFlags| flags & bit(flag) != 0;
    StatusFlags {
        sneaking: has(ActorFlags::Sneaking),
        sprinting: has(ActorFlags::Sprinting),
        gliding: has(ActorFlags::Gliding),
        swimming: has(ActorFlags::Swimming),
        crawling: has(ActorFlags::Crawling),
    }
}

pub fn decode_input(packet: &PlayerAuthInputPacket<BedrockProtocol>) -> MovementInput {
    let flags = &packet.input_data;
    let has = |flag: PlayerAuthInputData| flags.contains(&flag);
    MovementInput {
        eye_position: Vec3::new(packet.player_position.0, packet.player_position.1, packet.player_position.2),
        rotation: Vec2::new(packet.player_rotation.0, packet.player_rotation.1),
        move_vector: Vec2::new(packet.move_vector.0, packet.move_vector.1),
        delta: Vec3::new(packet.pos_delta.0, packet.pos_delta.1, packet.pos_delta.2),
        tick: packet.client_tick,
        flags: InputFlags {
            jumping: has(PlayerAuthInputData::StartJumping),
            jump_held: has(PlayerAuthInputData::Jumping),
            sneaking: has(PlayerAuthInputData::Sneaking),
            sprinting: has(PlayerAuthInputData::Sprinting),
            start_sprinting: has(PlayerAuthInputData::StartSprinting),
            stop_sprinting: has(PlayerAuthInputData::StopSprinting),
            start_sneaking: has(PlayerAuthInputData::StartSneaking),
            stop_sneaking: has(PlayerAuthInputData::StopSneaking),
            start_flying: has(PlayerAuthInputData::StartFlying),
            stop_flying: has(PlayerAuthInputData::StopFlying),
            ascend: has(PlayerAuthInputData::WantUp),
            ascend_slow: has(PlayerAuthInputData::WantUpSlow),
            descend: has(PlayerAuthInputData::WantDown),
            descend_slow: has(PlayerAuthInputData::WantDownSlow),
            start_gliding: has(PlayerAuthInputData::StartGliding),
            stop_gliding: has(PlayerAuthInputData::StopGliding),
            start_swimming: has(PlayerAuthInputData::StartSwimming),
            stop_swimming: has(PlayerAuthInputData::StopSwimming),
            start_crawling: has(PlayerAuthInputData::StartCrawling),
            stop_crawling: has(PlayerAuthInputData::StopCrawling),
        },
    }
}

pub fn correction_packet(message: &MovementCorrectionMessage) -> BedrockProtocol {
    BedrockProtocol::CorrectPlayerMovePredictionPacket(
        CorrectPlayerMovePredictionPacket {
            prediction_type: PredictionType::Player,
            position: (message.eye_position.x, message.eye_position.y, message.eye_position.z),
            velocity: (message.velocity.x, message.velocity.y, message.velocity.z),
            rotation: (0.0, 0.0),
            vehicle_angular_velocity: None,
            on_ground: message.on_ground,
            tick: message.tick,
        }
        .into(),
    )
}

pub fn movement_attributes_packet(actor: &ActorId, attributes: &MovementAttributes) -> BedrockProtocol {
    let attribute = |name: &str, value: f32| AttributeData {
        min_value: 0.0,
        max_value: f32::MAX,
        current_value: value,
        default_min: 0.0,
        default_max: f32::MAX,
        default_value: value,
        attribute_name: name.to_string(),
        attribute_modifiers: vec![],
    };
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![
                attribute("minecraft:movement", attributes.speed),
                attribute("minecraft:underwater_movement", attributes.underwater_speed),
                attribute("minecraft:lava_movement", attributes.lava_speed),
            ],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn decode_player_input(
    mut reader: MessageReader<PacketReceivedMessage>,
    items: Res<ItemRegistry>,
    players: Query<(&Session, &PlayerInventory, &AuthoritativeMovement, Option<&PlayerFlags>)>,
    mut writer: MessageWriter<MovementInputMessage>,
) {
    for event in reader.read() {
        let BedrockProtocol::PlayerAuthInputPacket(packet) = &event.packet else {
            continue;
        };
        let Ok((session, inventory, movement, flags)) = players.get(event.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let mut input = decode_input(packet);
        if !elytra_equipped(inventory, &items) {
            input.flags.start_gliding = false;
            input.flags.stop_gliding |= movement.state.gliding || flags.is_some_and(|flags| flags.gliding);
        }
        writer.write(MovementInputMessage { entity: event.entity, input });
    }
}

pub fn decode_client_report(mut reader: MessageReader<PacketReceivedMessage>, mut players: Query<(&mut Session, &ActorId, &Gamemode)>, mut writer: MessageWriter<ClientReportMessage>) {
    let mut corrected: Vec<Entity> = Vec::new();
    for event in reader.read() {
        let BedrockProtocol::MovementPredictionSyncPacket(packet) = &event.packet else {
            continue;
        };
        let Ok((mut session, actor, gamemode)) = players.get_mut(event.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if (packet.flags ^ gamemode.actor_flag_bits()) & mode_flag_mask() != 0 && !corrected.contains(&event.entity) {
            corrected.push(event.entity);
            session.send(gamemode.actor_data_packet(actor));
        }
        writer.write(ClientReportMessage {
            entity: event.entity,
            report: ReportedState {
                attributes: MovementAttributes {
                    speed: packet.speed,
                    underwater_speed: packet.underwater_speed,
                    lava_speed: packet.lava_speed,
                    jump_strength: packet.jump_strength,
                },
                flying: packet.is_flying,
                status: status_from_flags(packet.flags),
                bounds: [packet.bounding_box.0, packet.bounding_box.1, packet.bounding_box.2],
            },
        });
    }
}

pub fn send_movement_kicks(mut reader: MessageReader<MovementKickMessage>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        if let Ok(mut session) = sessions.get_mut(message.entity) {
            session.close(Some("multiplayer.disconnect.invalid_player_movement"));
        }
    }
}

pub fn send_corrections(mut reader: MessageReader<MovementCorrectionMessage>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        if let Ok(mut session) = sessions.get_mut(message.entity) {
            session.send(correction_packet(message));
        }
    }
}

pub fn send_resyncs(mut reader: MessageReader<ClientResyncMessage>, mut players: Query<(&mut Session, &ActorId, &Gamemode, &FlySpeed, &CommandPermission, &AuthoritativeMovement)>) {
    for message in reader.read() {
        let Ok((mut session, actor, gamemode, fly_speed, permission, movement)) = players.get_mut(message.entity) else {
            continue;
        };
        if message.discrepancy.attributes {
            session.send(movement_attributes_packet(actor, &movement.state.attributes));
        }
        if message.discrepancy.flying {
            session.send(gamemode.abilities_packet(actor, permission.0, Some(movement.state.flying), *fly_speed));
        }
        if message.discrepancy.status {
            session.send(gamemode.actor_data_packet(actor));
        }
    }
}
