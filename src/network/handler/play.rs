use crate::chat::{ChatIds, ChatRequest, exceeds_length, handle_text};
use crate::command::dispatch::{CommandPreprocessMessage, CommandRequestedMessage};
use crate::command::permission::CommandPermission;
use crate::core::config::{NetworkConfig, PermissionConfig, ServerConfig};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::world_state::WorldState;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::handler::form::{FormResponseMessage, handle_modal_form_response};
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::effect::Effects;
use crate::player::experience::{Experience, experience_attributes};
use crate::player::forms::PendingForms;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::health::{Dead, Health, RespawnRequestMessage};
use crate::player::hunger::{Hunger, MAX_FOOD, START_SATURATION};
use crate::player::identity::PlayerIdentity;
use crate::player::inventory::PlayerInventory;
use crate::player::movement::{MoveReview, MoveVerdict, MovementState, elytra_equipped, glide_allowance};
use crate::player::{PendingTeleport, PlayerFlags, resync};
use crate::registry::command_registry::CommandRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bedrock::protocol::v662::enums::PlayerActionType;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bedrock::protocol::v2168::enums::PlayerAuthInputData;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, Without};
use bevy_ecs::system::SystemParam;
use glam::{Vec2, Vec3};
use tracing::{debug, info};

const MAX_HORIZONTAL_POSITION: f32 = 3.0e7;
const MAX_VERTICAL_POSITION: f32 = 2048.;

#[derive(Message, Clone, Debug)]
pub enum PlayerConnectionMessage {
    PreLogin { entity: Entity },
    Login { entity: Entity, name: String, xuid: String },
    Joined { entity: Entity, name: String },
    Quit { entity: Entity, name: String },
}

type Entering = (
    &'static mut Session,
    &'static ActorId,
    &'static PlayerIdentity,
    &'static Gamemode,
    &'static FlySpeed,
    &'static Health,
    &'static Hunger,
    &'static Experience,
);

pub fn on_enter_play(
    mut sessions: Query<Entering>,
    commands: Res<CommandRegistry>,
    permissions: Res<PermissionConfig>,
    world_state: Res<WorldState>,
    mut entities: Commands,
    mut state_reader: MessageReader<SessionStateChangedMessage>,
    mut join_writer: MessageWriter<PlayerConnectionMessage>,
) {
    for ev in state_reader.read() {
        if ev.to != SessionState::Play {
            continue;
        }
        let Ok((mut session, actor, identity, gamemode, fly_speed, health, hunger, experience)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        debug!("on_enter_play");

        info!("{} joined the game", identity.name());

        let permission = permissions.level_of(identity.name(), identity.xuid());
        entities.entity(ev.entity).insert(CommandPermission(permission));

        join_writer.write(PlayerConnectionMessage::Joined {
            entity: ev.entity,
            name: identity.name().to_string(),
        });

        session.send(BedrockProtocol::AvailableCommandsPacket(commands.to_packet().into()));
        crate::world::weather::send_weather(&world_state, &mut session);

        // spectators never touch the ground, so one joining starts out flying
        session.send(gamemode.actor_data_packet(actor));
        session.send(gamemode.abilities_packet(actor, permission, Some(!gamemode.has_collision()), *fly_speed));

        let attribute = |name: &str, min: f32, max: f32, value: f32, default: f32| AttributeData {
            min_value: min,
            max_value: max,
            current_value: value,
            default_min: min,
            default_max: max,
            default_value: default,
            attribute_name: name.to_string(),
            attribute_modifiers: vec![],
        };

        session.send(BedrockProtocol::UpdateAttributesPacket(
            UpdateAttributesPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                attribute_list: [
                    attribute("minecraft:movement", 0.0, f32::MAX, 0.1, 0.1),
                    attribute("minecraft:underwater_movement", 0.0, f32::MAX, 0.02, 0.02),
                    attribute("minecraft:lava_movement", 0.0, f32::MAX, 0.02, 0.02),
                    attribute("minecraft:health", 0.0, health.max(), health.current(), health.max()),
                    attribute("minecraft:player.hunger", 0.0, MAX_FOOD, hunger.food, MAX_FOOD),
                    attribute("minecraft:player.saturation", 0.0, MAX_FOOD, hunger.saturation, START_SATURATION),
                    attribute("minecraft:player.exhaustion", 0.0, 5.0, hunger.exhaustion, 0.0),
                ]
                .into_iter()
                .chain(experience_attributes(experience))
                .collect(),
                ticks_since_sim_started: 0,
            }
            .into(),
        ));
    }
}

#[derive(Component, Debug)]
pub struct QuitAnnounced;

pub fn on_quit(sessions: Query<(Entity, &Session, &PlayerIdentity), Without<QuitAnnounced>>, mut quit_writer: MessageWriter<PlayerConnectionMessage>, mut commands: Commands) {
    for (entity, session, identity) in &sessions {
        if !session.is_closed() || session.get_state() != SessionState::Play {
            continue;
        }

        commands.entity(entity).insert(QuitAnnounced);

        info!("{} left the game", identity.name());

        quit_writer.write(PlayerConnectionMessage::Quit {
            entity,
            name: identity.name().to_string(),
        });
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub enum PlayerInputMessage {
    Moved {
        entity: Entity,
        from_position: Vec3,
        to_position: Vec3,
        from_rotation: Vec2,
        to_rotation: Vec2,
    },
    Actions {
        entity: Entity,
        sprinting: Option<bool>,
        jumped: bool,
    },
}

type PlayingActor = (
    &'static mut Transform,
    &'static mut PendingTeleport,
    &'static mut MovementState,
    &'static ActorId,
    &'static Gamemode,
    &'static mut PendingForms,
    &'static mut Session,
    &'static PlayerIdentity,
    Has<Dead>,
    &'static mut PlayerFlags,
    &'static Effects,
    &'static PlayerInventory,
);

#[derive(SystemParam)]
pub struct PlayParams<'w, 's> {
    network: Res<'w, NetworkConfig>,
    server: Res<'w, ServerConfig>,
    server_state: Res<'w, ServerState>,
    items: Res<'w, ItemRegistry>,
    packet_reader: MessageReader<'w, 's, PacketReceivedMessage>,
    chat_ids: ResMut<'w, ChatIds>,
    chat_writer: MessageWriter<'w, ChatRequest>,
    command_preprocess_writer: MessageWriter<'w, CommandPreprocessMessage>,
    command_writer: MessageWriter<'w, CommandRequestedMessage>,
    input_writer: MessageWriter<'w, PlayerInputMessage>,
    form_writer: MessageWriter<'w, FormResponseMessage>,
    respawn_writer: MessageWriter<'w, RespawnRequestMessage>,
    query: Query<'w, 's, PlayingActor>,
}

pub fn handle_play(params: PlayParams) {
    let PlayParams {
        network,
        server,
        server_state,
        items,
        mut packet_reader,
        mut chat_ids,
        mut chat_writer,
        mut command_preprocess_writer,
        mut command_writer,
        mut input_writer,
        mut form_writer,
        mut respawn_writer,
        mut query,
    } = params;
    for ev in packet_reader.read() {
        let Ok((mut transform, mut pending_teleport, mut movement, actor, gamemode, mut forms, mut session, identity, dead, mut flags, effects, inventory)) = query.get_mut(ev.entity) else {
            continue;
        };

        if session.get_state() != SessionState::Play {
            continue;
        }

        if flags.gliding && !elytra_equipped(inventory, &items) {
            flags.gliding = false;
        }

        match &ev.packet {
            BedrockProtocol::PlayerActionPacket(packet) if matches!(packet.action, PlayerActionType::Respawn) => {
                respawn_writer.write(RespawnRequestMessage { entity: ev.entity });
            }
            BedrockProtocol::PlayerActionPacket(packet) => {
                let mut next = *flags;
                next.apply_action(&packet.action);
                flags.set_if_neq(next);
            }
            BedrockProtocol::PlayerAuthInputPacket(_) if dead => {}
            BedrockProtocol::PlayerAuthInputPacket(packet) => {
                let (x, y, z) = packet.player_position;
                let new_position = Vec3::new(x, y, z);
                let (pitch, yaw) = packet.player_rotation;
                let new_rotation = Vec2::new(pitch, yaw);

                if !is_valid_movement(new_position, new_rotation) {
                    debug!("ignoring invalid movement from {}: {} {}", identity.name(), new_position, new_rotation);
                    continue;
                }

                let limits = &server.movement;
                if limits.enabled {
                    let review = movement.review(
                        &mut pending_teleport,
                        limits,
                        transform.position,
                        new_position,
                        server_state.tick(),
                        gamemode.allows_flying() || flags.gliding,
                        glide_allowance(effects.move_allowance(), flags.gliding),
                    );
                    match review {
                        MoveReview::AwaitingTeleport => continue,
                        MoveReview::Verdict(MoveVerdict::Accepted) => {}
                        MoveReview::Verdict(verdict) => {
                            debug!("rejecting movement from {}: {} to {}", identity.name(), transform.position, new_position);
                            resync(&mut session, actor, &transform, &mut pending_teleport);
                            if verdict == MoveVerdict::Kick {
                                info!("{} was kicked for repeated invalid movement", identity.name());
                                session.close(Some("multiplayer.disconnect.invalid_player_movement"));
                            }
                            continue;
                        }
                    }
                } else if !pending_teleport.accepts(new_position) {
                    continue;
                }

                if new_position != transform.position || new_rotation != transform.rotation {
                    input_writer.write(PlayerInputMessage::Moved {
                        entity: ev.entity,
                        from_position: transform.position,
                        to_position: new_position,
                        from_rotation: transform.rotation,
                        to_rotation: new_rotation,
                    });
                }

                let has = |flag: PlayerAuthInputData| packet.input_data.contains(&flag);
                let sprinting = if has(PlayerAuthInputData::StopSprinting) {
                    Some(false)
                } else if has(PlayerAuthInputData::StartSprinting) || has(PlayerAuthInputData::Sprinting) {
                    Some(true)
                } else {
                    None
                };
                let mut next = *flags;
                next.apply_input(has);
                flags.set_if_neq(next);
                let jumped = has(PlayerAuthInputData::StartJumping);
                if sprinting.is_some() || jumped {
                    input_writer.write(PlayerInputMessage::Actions { entity: ev.entity, sprinting, jumped });
                }

                transform.position = new_position;
                transform.rotation = new_rotation;
            }
            BedrockProtocol::TextPacket(packet) => handle_text(ev.entity, packet, identity, &mut session, network.limits.max_chat_length, &mut chat_ids, &mut chat_writer),
            BedrockProtocol::CommandRequestPacket(packet) => {
                if exceeds_length(&packet.command, network.limits.max_command_length) {
                    debug!("ignoring an overlong command line from {}", identity.name());
                    continue;
                }

                command_preprocess_writer.write(CommandPreprocessMessage {
                    entity: ev.entity,
                    line: packet.command.clone(),
                });

                command_writer.write(CommandRequestedMessage {
                    entity: ev.entity,
                    line: packet.command.clone(),
                });
            }
            BedrockProtocol::ModalFormResponsePacket(packet) => handle_modal_form_response(ev.entity, packet, &mut forms, &mut form_writer),
            packet => {
                let count = session.unhandled_packets.entry(packet.as_ref().meta().name).or_insert(0);
                *count = count.saturating_add(1);
            }
        }
    }
}

fn is_valid_movement(position: Vec3, rotation: Vec2) -> bool {
    position.is_finite() && rotation.is_finite() && position.x.abs() < MAX_HORIZONTAL_POSITION && position.z.abs() < MAX_HORIZONTAL_POSITION && position.y.abs() < MAX_VERTICAL_POSITION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_movement() {
        assert!(is_valid_movement(Vec3::new(10., 64., -300.), Vec2::new(12., 270.)));
    }

    #[test]
    fn rejects_non_finite_values() {
        assert!(!is_valid_movement(Vec3::new(f32::NAN, 64., 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., f32::INFINITY, 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::ZERO, Vec2::new(0., f32::NAN)));
    }

    #[test]
    fn rejects_out_of_range_positions() {
        assert!(!is_valid_movement(Vec3::new(3.0e7, 64., 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., 64., -3.5e7), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., 5000., 0.), Vec2::ZERO));
    }
}
