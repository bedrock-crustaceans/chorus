use crate::chat::net::handle_text;
use crate::chat::{CHAT_BYPASS, CHAT_NOTICE, ChatIds, ChatRequest, valid_line};
use crate::command::dispatch::{CommandLineReceived, CommandRequested};
use crate::command::permission::CommandPermission;
use crate::core::config::{NetworkConfig, PermissionConfig};
use crate::entity::components::actor_id::ActorId;
use crate::form::decode::handle_modal_form_response;
use crate::form::{FormResponded, PendingForms};
use crate::inventory::PlayerInventory;
use crate::level::{DimensionId, LevelStates};
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::PlayerFlags;
use crate::player::experience::Experience;
use crate::player::experience::sync::experience_attributes;
use crate::player::gamemode::{Flight, FlySpeed, Gamemode, MayFly};
use crate::player::health::{Health, RespawnPointRequest, RespawnRequest};
use crate::player::hunger::{Hunger, MAX_FOOD, START_SATURATION};
use crate::player::identity::PlayerIdentity;
use crate::player::recipe_book::{RecipeBook, SentRecipeBook, join_packet};
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::registry::command_registry::CommandRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bedrock::protocol::v662::enums::PlayStatus;
use bedrock::protocol::v662::enums::PlayerRespawnState;
use bedrock::protocol::v662::packets::ModalFormResponsePacket;
use bedrock::protocol::v662::packets::RespawnPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::AttributeData;
use bedrock::protocol::v729::packets::UpdateAttributesPacket;
use bedrock::protocol::v898::packets::CommandRequestPacket;
use bedrock::protocol::v898::packets::TextPacket;
use bedrock::protocol::v2259::enums::PlayerActionType;
use bedrock::protocol::v2259::enums::TextPacketType;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res, ResMut, With, Without};
use bevy_ecs::system::SystemParam;
use chorus_core::permission_nodes::Permissions;
use tracing::{debug, info};

#[derive(Message, Clone, Debug)]
pub enum PlayerConnectionChanged {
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
    &'static RecipeBook,
    Option<&'static MayFly>,
    &'static DimensionId,
);

pub fn on_enter_play(
    mut sessions: Query<Entering>,
    commands: Res<CommandRegistry>,
    permissions: Res<PermissionConfig>,
    states: LevelStates,
    recipes: Res<RecipeRegistry>,
    mut entities: Commands,
    mut state_reader: MessageReader<SessionStateChanged>,
    mut join_writer: MessageWriter<PlayerConnectionChanged>,
) {
    for ev in state_reader.read() {
        if ev.to != SessionState::Play {
            continue;
        }
        let Ok((mut session, actor, identity, gamemode, fly_speed, health, hunger, experience, recipe_book, may_fly, dimension)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        debug!("on_enter_play");

        info!("{} joined the game", identity.name());

        let permission = permissions.level_of(identity.name(), identity.xuid());
        entities.entity(ev.entity).insert(CommandPermission(permission));

        join_writer.write(PlayerConnectionChanged::Joined {
            entity: ev.entity,
            name: identity.name().to_string(),
        });

        session.send(BedrockProtocol::AvailableCommandsPacket(crate::command::sync::available_commands(&commands).into()));
        crate::world::weather::send_weather(states.state_or_default(*dimension), &mut session);

        entities.entity(ev.entity).insert(crate::player::gamemode::sync::SentGamemode(*gamemode));
        session.send(gamemode.actor_data_packet(actor));
        entities.entity(ev.entity).insert(SentRecipeBook(*recipe_book));
        if let Some(packet) = join_packet(*recipe_book, &recipes) {
            session.send(packet);
        }
        let flight = Flight::of(gamemode, may_fly);
        session.send(gamemode.abilities_packet(actor, permission, flight, Some(flight.held), *fly_speed));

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

pub fn on_quit(sessions: Query<(Entity, &Session, &PlayerIdentity), Without<QuitAnnounced>>, mut quit_writer: MessageWriter<PlayerConnectionChanged>, mut commands: Commands) {
    for (entity, session, identity) in &sessions {
        if !session.is_closed() || session.get_state() != SessionState::Play {
            continue;
        }

        commands.entity(entity).insert(QuitAnnounced);

        info!("{} left the game", identity.name());

        quit_writer.write(PlayerConnectionChanged::Quit {
            entity,
            name: identity.name().to_string(),
        });
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerInputReceived {
    pub entity: Entity,
    pub sprinting: Option<bool>,
    pub jumped: bool,
}

type PlayingActor = (&'static mut PendingForms, &'static mut Session, &'static PlayerIdentity, &'static mut PlayerFlags);

#[derive(SystemParam)]
pub struct PlayParams<'w, 's> {
    permissions: Option<Res<'w, Permissions>>,
    network: Res<'w, NetworkConfig>,
    actions: MessageReader<'w, 's, PacketReceived<PlayerActionPacket<BedrockProtocol>>>,
    respawns: MessageReader<'w, 's, PacketReceived<RespawnPacket<BedrockProtocol>>>,
    texts: MessageReader<'w, 's, PacketReceived<TextPacket<BedrockProtocol>>>,
    command_lines: MessageReader<'w, 's, PacketReceived<CommandRequestPacket<BedrockProtocol>>>,
    form_responses: MessageReader<'w, 's, PacketReceived<ModalFormResponsePacket<BedrockProtocol>>>,
    chat_ids: ResMut<'w, ChatIds>,
    chat_writer: MessageWriter<'w, ChatRequest>,
    command_preprocess_writer: MessageWriter<'w, CommandLineReceived>,
    command_writer: MessageWriter<'w, CommandRequested>,
    form_writer: MessageWriter<'w, FormResponded>,
    respawn_writer: MessageWriter<'w, RespawnRequest>,
    respawn_point_writer: MessageWriter<'w, RespawnPointRequest>,
    query: Query<'w, 's, PlayingActor, With<PlayerInventory>>,
}

pub fn handle_play(params: PlayParams) {
    let PlayParams {
        network,
        mut actions,
        mut respawns,
        mut texts,
        mut command_lines,
        mut form_responses,
        mut chat_ids,
        permissions,
        mut chat_writer,
        mut command_preprocess_writer,
        mut command_writer,
        mut form_writer,
        mut respawn_writer,
        mut respawn_point_writer,
        mut query,
    } = params;
    for ev in actions.read() {
        let Ok((_, session, _, mut flags)) = query.get_mut(ev.entity) else { continue };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if matches!(ev.packet.action, PlayerActionType::Respawn) {
            respawn_writer.write(RespawnRequest { entity: ev.entity });
            continue;
        }
        let mut next = *flags;
        next.apply_action(&ev.packet.action);
        flags.set_if_neq(next);
    }

    for ev in respawns.read() {
        let playing = query.get(ev.entity).is_ok_and(|(_, session, _, _)| session.get_state() == SessionState::Play);
        if playing && matches!(ev.packet.state, PlayerRespawnState::ClientReadyToSpawn) {
            respawn_point_writer.write(RespawnPointRequest { entity: ev.entity });
        }
    }

    for ev in texts.read() {
        let Ok((_, mut session, identity, _)) = query.get_mut(ev.entity) else { continue };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if let TextPacketType::Chat { message, .. } = &ev.packet.message_type
            && valid_line(message, network.limits.max_chat_length)
            && !message.trim().is_empty()
            && permissions.as_ref().and_then(|nodes| nodes.resolve(identity.name(), identity.xuid(), CHAT_BYPASS)) != Some(true)
            && !session.allow_chat(message, std::time::Instant::now())
        {
            session.send(crate::chat::net::system_text(CHAT_NOTICE.into()));
            continue;
        }
        handle_text(ev.entity, &ev.packet, identity, &mut session, network.limits.max_chat_length, &mut chat_ids, &mut chat_writer);
    }

    for ev in command_lines.read() {
        let Ok((_, session, identity, _)) = query.get(ev.entity) else { continue };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if !valid_line(&ev.packet.command, network.limits.max_command_length) {
            debug!("ignoring an invalid command line from {}", identity.name());
            continue;
        }
        command_preprocess_writer.write(CommandLineReceived {
            entity: ev.entity,
            line: ev.packet.command.clone(),
        });
        command_writer.write(CommandRequested {
            entity: ev.entity,
            line: ev.packet.command.clone(),
        });
    }

    for ev in form_responses.read() {
        let Ok((mut forms, session, _, _)) = query.get_mut(ev.entity) else { continue };
        if session.get_state() != SessionState::Play {
            continue;
        }
        handle_modal_form_response(ev.entity, &ev.packet, &mut forms, &mut form_writer);
    }
}
