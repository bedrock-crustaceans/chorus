use crate::actor::properties::{ActorPropertyRegistry, PLAYER_ENTITY_TYPE};
use crate::core::config::LevelConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::entity::entity::Entity as PlayerEntity;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::level::world_state::{RuleValue, WorldState};
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::Player;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::identity::PlayerIdentity;
use crate::player::persistence::JoinState;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::config::ServerAuthConfig;
use crate::world::announce::{network_difficulty, player_spawn_changed};
use bedrock::protocol::v662::enums::{ChatRestrictionLevel, EditorWorldType, GamePublishSetting, GeneratorType, PlayStatus, PlayerPermissionLevel, SpawnBiomeType};
use bedrock::protocol::v662::packets::ChunkRadiusUpdatedPacket;
use bedrock::protocol::v662::types::{ActorRuntimeID, ActorUniqueID, BaseGameVersion, EduSharedUriResource, Experiments, NetworkPermissions, SpawnSettings};
use bedrock::protocol::v712::packets::JigsawStructureDataPacket;
use bedrock::protocol::v818::types::SyncedPlayerMovementSettings;
use bedrock::protocol::v944::packets::VoxelShapesPacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2168::enums::EducationEditionOffer;
use bedrock::protocol::v2168::packets::{BlockProperty, StartGamePacket};
use bedrock::protocol::v2225::types::{EditorLevelMigrationVersion, GameRuleLegacyChanged, GameRuleLegacyData, GameRuleLegacyType, LevelSettings};
use bedrock::protocol::{ProtoVersion, ProtoVersionPackets};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query};
use bevy_ecs::system::{Res, ResMut, SystemParam};
use glam::{IVec3, Vec2, Vec3};
use indexmap::IndexMap;
use nbtx::ValueList;
use std::sync::LazyLock;
use tracing::{debug, warn};

static BLOCK_PROPERTIES: LazyLock<Vec<BlockProperty>> = LazyLock::new(|| decode_block_definitions(chorus_block::BLOCK_DEFINITIONS));

fn field<'a>(compound: &'a nbtx::Compound, name: &str) -> Option<&'a nbtx::Value> {
    compound.iter().find(|(key, _)| AsRef::<[u8]>::as_ref(key) == name.as_bytes()).map(|(_, value)| value)
}

fn decode_block_definitions(bytes: &[u8]) -> Vec<BlockProperty> {
    let mut reader = bytes;
    let value: nbtx::Value = nbtx::from_be_bytes(&mut reader).expect("the block definitions are big-endian NBT");
    let nbtx::Value::Compound(root) = value else { panic!("the block definitions root is a compound") };
    let Some(nbtx::Value::List(list)) = field(&root, "properties") else {
        panic!("the block definitions have a properties list")
    };
    list.iter()
        .map(|entry| {
            let nbtx::Value::Compound(entry) = entry else { panic!("a block definition is a compound") };
            let Some(nbtx::Value::String(name)) = field(&entry, "name") else {
                panic!("a block definition has a name")
            };
            let Some(nbtx::Value::Compound(definition)) = field(&entry, "properties") else {
                panic!("a block definition has properties")
            };
            BlockProperty {
                block_name: name.to_string(),
                block_definition: definition.iter().map(|(key, value)| (key.to_string(), value.clone())).collect(),
            }
        })
        .collect()
}

#[derive(SystemParam)]
pub struct SetupParams<'w, 's> {
    sessions: Query<'w, 's, (&'static mut Session, &'static PlayerIdentity)>,
    server_state: ResMut<'w, ServerState>,
    items: Res<'w, ItemRegistry>,
    level: Res<'w, Level>,
    properties: Option<Res<'w, ActorPropertyRegistry>>,
    world_state: Res<'w, WorldState>,
    config: Res<'w, ServerAuthConfig>,
    state_reader: MessageReader<'w, 's, SessionStateChangedMessage>,
    commands: Commands<'w, 's>,
}

pub fn on_enter_setup(params: SetupParams) {
    let SetupParams {
        mut sessions,
        mut server_state,
        items,
        level,
        properties,
        world_state,
        config,
        mut state_reader,
        mut commands,
    } = params;

    for ev in state_reader.read() {
        if ev.to != SessionState::Setup {
            continue;
        }

        let Ok((mut session, identity)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        let actor = ActorId {
            unique_id: rand::random(),
            runtime_id: server_state.get_runtime_id(),
        };

        session.send_immediate(BedrockProtocol::VoxelShapesPacket(
            VoxelShapesPacket {
                shapes: vec![],
                names: vec![],
                custom_shape_count: 0,
            }
            .into(),
        ));

        session.send_immediate(BedrockProtocol::JigsawStructureDataPacket(
            JigsawStructureDataPacket {
                jigsaw_structure_data_tag: nbtx::Value::Compound({
                    let mut compound = IndexMap::new();
                    compound.insert("processors".into(), nbtx::Value::List(ValueList::Compound(vec![])));
                    compound.insert("template_pools".into(), nbtx::Value::List(ValueList::Compound(vec![])));
                    compound.insert("jigsaws".into(), nbtx::Value::List(ValueList::Compound(vec![])));
                    compound.insert("structure_sets".into(), nbtx::Value::List(ValueList::Compound(vec![])));
                    compound
                }),
            }
            .into(),
        ));

        let player_properties = properties.as_deref().and_then(|registry| registry.network_data(PLAYER_ENTITY_TYPE)).unwrap_or_default();
        let JoinState {
            position,
            rotation,
            dimension,
            gamemode,
            inventory,
            ender_chest,
            health,
            hunger,
            spawn,
            effects,
            experience,
        } = JoinState::for_player(identity, &level, &items, Gamemode::from_id(world_state.default_gamemode).unwrap_or_default());
        send_start_game(
            &actor,
            gamemode,
            &world_state,
            position,
            rotation,
            dimension,
            level.spawn,
            player_properties,
            config.movement.rewind_history_size(),
            &mut session,
        );
        crate::world::time::send_time(&world_state, &mut session);

        if let Some(spawn) = &spawn {
            session.send_immediate(player_spawn_changed(spawn.position, spawn.dimension));
        }

        session.send_immediate(BedrockProtocol::ItemComponentPacket(items.to_packet().into()));

        commands.entity(ev.entity).insert((
            Player,
            actor,
            Transform { rotation, ..Transform::at(position) },
            PlayerEntity::default("minecraft:player".to_string()),
            DimensionId(dimension),
            gamemode,
            inventory,
            ender_chest,
            health,
            hunger,
            effects,
            experience,
        ));
        if let Some(spawn) = spawn {
            commands.entity(ev.entity).insert(spawn);
        }
    }
}

fn game_rules(state: &WorldState) -> Vec<GameRuleLegacyChanged> {
    state
        .rule_list()
        .into_iter()
        .map(|(name, value)| GameRuleLegacyChanged {
            rule_name: name.to_owned(),
            can_be_modified_by_player: true,
            rule_type: match value {
                RuleValue::Bool(value) => GameRuleLegacyType::Bool(value),
                RuleValue::Int(value) => GameRuleLegacyType::Int(value),
            },
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn send_start_game(
    actor: &ActorId,
    gamemode: Gamemode,
    world_state: &WorldState,
    position: Vec3,
    rotation: Vec2,
    dimension: i32,
    spawn: IVec3,
    player_properties: std::collections::HashMap<String, nbtx::Value>,
    rewind_history_size: i32,
    session: &mut Session,
) {
    session.send_immediate(BedrockProtocol::StartGamePacket(
        StartGamePacket {
            target_actor_id: ActorUniqueID(actor.unique_id),
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_game_type: gamemode.game_type(),
            position: (position.x, position.y, position.z),
            rotation: (rotation.x, rotation.y),
            settings: LevelSettings {
                seed: 0,
                spawn_settings: SpawnSettings {
                    spawn_type: SpawnBiomeType::Default,
                    user_defined_biome_name: "plains".to_string(),
                    dimension,
                },
                generator_type: GeneratorType::Flat,
                game_type: Gamemode::from_id(world_state.default_gamemode).unwrap_or_default().game_type(),
                is_hardcore_enabled: false,
                game_difficulty: network_difficulty(world_state.difficulty),
                default_spawn_block_position: NetworkBlockPosition { x: spawn.x, y: spawn.y, z: spawn.z },
                achievements_disabled: false,
                editor_world_type: EditorWorldType::NonEditor,
                is_created_in_editor: false,
                is_exported_from_editor: false,
                editor_level_migration_version: EditorLevelMigrationVersion::Legacy,
                day_cycle_stop_time: if world_state.daylight_cycle { -1 } else { world_state.time as i32 },
                education_edition_offer: EducationEditionOffer::None,
                education_features_enabled: false,
                education_product_id: "".to_string(),
                rain_level: world_state.weather.rain_level,
                lightning_level: world_state.weather.lightning_level,
                has_confirmed_platform_locked_content: false,
                multiplayer_enabled: false,
                lan_broadcasting_enabled: false,
                xbox_live_broadcast_setting: GamePublishSetting::Public,
                platform_broadcast_setting: GamePublishSetting::Public,
                commands_enabled: true,
                texture_packs_required: false,
                rule_data: GameRuleLegacyData { rules_list: game_rules(world_state) },
                experiments: Experiments {
                    experiments: vec![],
                    ever_toggled: false,
                },
                bonus_chest_enabled: false,
                starting_map_enabled: false,
                player_permissions: PlayerPermissionLevel::Member as u8,
                server_chunk_tick_range: 0,
                locked_behaviour_pack: false,
                locked_resource_pack: false,
                from_locked_template: false,
                use_msa_gamer_tags: false,
                from_template: false,
                has_locked_template_settings: false,
                only_spawn_v1_villagers: false,
                persona_disabled: false,
                custom_skins_disabled: false,
                emote_chat_muted: false,
                base_game_version: BaseGameVersion("*".to_string()),
                limited_world_width: 0,
                limited_world_depth: 0,
                nether_type: false,
                edu_shared_uri_resource: EduSharedUriResource {
                    button_name: "".to_string(),
                    link_uri: "".to_string(),
                },
                override_force_experimental_gameplay: None,
                chat_restriction_level: ChatRestrictionLevel::None,
                disable_player_interactions: false,
                server_editor_connection_policy: 0,
                allow_anonymous_block_drops_in_editor_worlds: false,
            },
            level_id: "".to_string(),
            level_name: "".to_string(),
            template_content_identity: "".to_string(),
            is_trial: false,
            movement_settings: SyncedPlayerMovementSettings {
                rewind_history_size,
                server_authoritative_block_breaking: true,
            },
            current_level_time: world_state.world_ticks as u64,
            enchantment_seed: 0,
            block_properties: BLOCK_PROPERTIES.clone(),
            multiplayer_correlation_id: "".to_string(),
            enable_item_stack_net_manager: false,
            server_version: BedrockProtocol::GAME_VERSION.to_string(),
            player_property_data: player_properties,
            server_block_type_registry_checksum: 0,
            world_template_id: Default::default(),
            server_enabled_client_side_generation: false,
            block_network_ids_are_hashes: true,
            network_permissions: NetworkPermissions { server_auth_sound_enabled: false },
            server_join_information: None,
            server_id: "".to_string(),
            world_id: "".to_string(),
            scenario_id: "".to_string(),
            owner_id: "".to_string(),
        }
        .into(),
    ))
}

pub fn handle_setup(
    level: Res<LevelConfig>,
    mut packet_reader: MessageReader<PacketReceivedMessage>,
    items: Res<ItemRegistry>,
    properties: Option<Res<ActorPropertyRegistry>>,
    mut state_writer: MessageWriter<SessionStateChangedMessage>,
    mut query: Query<(&mut ChunkView, &ActorId, &mut Session)>,
) {
    for ev in packet_reader.read() {
        let Ok((mut view, actor, mut session)) = query.get_mut(ev.entity) else {
            continue;
        };
        let in_setup = session.get_state() == SessionState::Setup;
        match &ev.packet {
            BedrockProtocol::RequestChunkRadiusPacket(packet) => handle_request_chunk_radius(&level, packet, &mut view, &mut session, &items, properties.as_deref()),
            _ if !in_setup => {}
            BedrockProtocol::SetLocalPlayerAsInitializedPacket(packet) => handle_set_local_player_as_initialized(packet, actor, &mut session, &mut state_writer),
            packet => {
                let count = session.unhandled_packets.entry(packet.as_ref().meta().name).or_insert(0);
                *count = count.saturating_add(1);
            }
        }
    }
}

fn clamp_chunk_radius(requested: i32, view_distance: i32) -> i32 {
    requested.clamp(1, view_distance.max(1))
}

fn handle_request_chunk_radius(
    level: &LevelConfig,
    packet: &<BedrockProtocol as ProtoVersionPackets>::RequestChunkRadiusPacket,
    view: &mut ChunkView,
    session: &mut Session,
    items: &ItemRegistry,
    properties: Option<&ActorPropertyRegistry>,
) {
    let radius = clamp_chunk_radius(packet.chunk_radius, level.view_distance);
    debug!("RequestChunkRadius: requested={}, capped={}", packet.chunk_radius, radius);

    if view.radius != radius {
        view.center = None;
    }
    view.radius = radius;

    session.send(BedrockProtocol::ChunkRadiusUpdatedPacket(ChunkRadiusUpdatedPacket { chunk_radius: radius }.into()));

    if !session.take_first_setup_response() {
        return;
    }

    for packet in properties.map(ActorPropertyRegistry::sync_packets).unwrap_or_default() {
        session.send(packet);
    }

    session.send(BedrockProtocol::BiomeDefinitionListPacket(crate::level::biome::definitions::definition_list().into()));

    session.send(crate::vanilla::camera::presets_packet());

    session.send_play_status(PlayStatus::PlayerSpawn, false);

    session.send(BedrockProtocol::CraftingDataPacket(items.to_crafting_packet().into()));
    session.send(BedrockProtocol::CreativeContentPacket(items.to_creative_packet().into()));
}

fn handle_set_local_player_as_initialized(
    packet: &<BedrockProtocol as ProtoVersionPackets>::SetLocalPlayerAsInitializedPacket,
    actor: &ActorId,
    session: &mut Session,
    state_writer: &mut MessageWriter<SessionStateChangedMessage>,
) {
    if packet.player_id.0 != actor.runtime_id {
        warn!("received unexpected player_id {}, expected {}", packet.player_id.0, actor.runtime_id);
        return;
    };

    session.set_state(SessionState::Play, state_writer);
}

#[cfg(test)]
mod tests {
    use super::{clamp_chunk_radius, decode_block_definitions};

    #[test]
    fn clamps_to_valid_range() {
        assert_eq!(clamp_chunk_radius(-5, 16), 1);
        assert_eq!(clamp_chunk_radius(i32::MIN, 16), 1);
        assert_eq!(clamp_chunk_radius(0, 16), 1);
        assert_eq!(clamp_chunk_radius(8, 16), 8);
        assert_eq!(clamp_chunk_radius(100, 16), 16);
        assert_eq!(clamp_chunk_radius(8, 0), 1);
        assert_eq!(clamp_chunk_radius(8, -3), 1);
    }

    #[test]
    fn data_driven_block_definitions_are_complete() {
        let properties = decode_block_definitions(chorus_block::BLOCK_DEFINITIONS);
        assert_eq!(properties.len(), 98);
        let wool = properties.iter().find(|property| property.block_name == "minecraft:white_wool_stairs").expect("white wool stairs");
        assert!(wool.block_definition.contains_key("vanilla_block_data"));
        assert!(wool.block_definition.contains_key("components"));
    }
}
