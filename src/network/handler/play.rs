use crate::chat::{ChatIds, ChatRequest, exceeds_length};
use crate::command::dispatch::{CommandPreprocessMessage, CommandRequestedMessage};
use crate::command::permission::CommandPermission;
use crate::core::config::{NetworkConfig, PermissionConfig};
use crate::entity::components::actor_id::ActorId;
use crate::form::decode::handle_modal_form_response;
use crate::form::{FormResponseMessage, PendingForms};
use crate::level::world_state::WorldState;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::PlayerFlags;
use crate::player::experience::Experience;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::health::{Health, RespawnPointRequestMessage, RespawnRequestMessage};
use crate::player::hunger::{Hunger, MAX_FOOD, START_SATURATION};
use crate::player::identity::PlayerIdentity;
use crate::player::movement::elytra_equipped;
use crate::registry::command_registry::CommandRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::inventory::PlayerInventory;
use crate::vanilla::chat::handle_text;
use crate::vanilla::hunger::experience_attributes;
use bedrock::protocol::v662::enums::PlayStatus;
use bedrock::protocol::v662::enums::PlayerActionType;
use bedrock::protocol::v662::enums::PlayerRespawnState;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res, ResMut, Without};
use bevy_ecs::system::SystemParam;
use tracing::{debug, info};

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

        session.send(BedrockProtocol::AvailableCommandsPacket(crate::vanilla::commands::available_commands(&commands).into()));
        crate::world::weather::send_weather(&world_state, &mut session);

        entities.entity(ev.entity).insert(crate::vanilla::gamemode::SentGamemode(*gamemode));
        session.send(gamemode.actor_data_packet(actor));
        session.send(gamemode.abilities_packet(actor, permission, Some(!gamemode.has_collision()), *fly_speed));

        let movement = crate::movement::MovementAttributes::default();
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
                    attribute("minecraft:movement", 0.0, f32::MAX, movement.speed, movement.speed),
                    attribute("minecraft:underwater_movement", 0.0, f32::MAX, movement.underwater_speed, movement.underwater_speed),
                    attribute("minecraft:lava_movement", 0.0, f32::MAX, movement.lava_speed, movement.lava_speed),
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

        session.send_play_status(PlayStatus::PlayerSpawn, false);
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
pub struct PlayerInputMessage {
    pub entity: Entity,
    pub sprinting: Option<bool>,
    pub jumped: bool,
}

type PlayingActor = (
    &'static mut PendingForms,
    &'static mut Session,
    &'static PlayerIdentity,
    &'static mut PlayerFlags,
    &'static PlayerInventory,
);

#[derive(SystemParam)]
pub struct PlayParams<'w, 's> {
    network: Res<'w, NetworkConfig>,
    items: Res<'w, ItemRegistry>,
    packet_reader: MessageReader<'w, 's, PacketReceivedMessage>,
    chat_ids: ResMut<'w, ChatIds>,
    chat_writer: MessageWriter<'w, ChatRequest>,
    command_preprocess_writer: MessageWriter<'w, CommandPreprocessMessage>,
    command_writer: MessageWriter<'w, CommandRequestedMessage>,
    form_writer: MessageWriter<'w, FormResponseMessage>,
    respawn_writer: MessageWriter<'w, RespawnRequestMessage>,
    respawn_point_writer: MessageWriter<'w, RespawnPointRequestMessage>,
    query: Query<'w, 's, PlayingActor>,
}

pub fn handle_play(params: PlayParams) {
    let PlayParams {
        network,
        items,
        mut packet_reader,
        mut chat_ids,
        mut chat_writer,
        mut command_preprocess_writer,
        mut command_writer,
        mut form_writer,
        mut respawn_writer,
        mut respawn_point_writer,
        mut query,
    } = params;
    for ev in packet_reader.read() {
        let Ok((mut forms, mut session, identity, mut flags, inventory)) = query.get_mut(ev.entity) else {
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
            BedrockProtocol::RespawnPacket(packet) if matches!(packet.state, PlayerRespawnState::ClientReadyToSpawn) => {
                respawn_point_writer.write(RespawnPointRequestMessage { entity: ev.entity });
            }
            BedrockProtocol::PlayerActionPacket(packet) => {
                let mut next = *flags;
                next.apply_action(&packet.action);
                flags.set_if_neq(next);
            }
            BedrockProtocol::PlayerAuthInputPacket(_) => {}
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
