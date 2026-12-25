use crate::actor::kind::ActorRegistry;
use crate::actor::properties::{ActorPropertyRegistry, PLAYER_ENTITY_TYPE};
use crate::core::config::LevelConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::world_state::{RuleValue, WorldState};
use crate::level::{DimensionAccess, Dimensions, LevelStates, Levels};
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::Player;
use crate::player::chunk_view::ChunkView;
use crate::player::enchant_seed::{ENCHANT_SEED_KEY, EnchantSeed};
use crate::player::gamemode::Gamemode;
use crate::player::movement::MovementConfig;
use crate::player::persistence::{JoinState, PlayerPrefetch};
use crate::protocol::ProtoVersion;
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::camera_registry::CameraRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::server::ServerState;
use crate::world::announce::{SentLevel, network_difficulty, player_spawn_changed};
use crate::world::dimensions::DimensionRegistry;
use bedrock::protocol::v662::enums::ChatRestrictionLevel;
use bedrock::protocol::v662::enums::EditorWorldType;
use bedrock::protocol::v662::enums::GamePublishSetting;
use bedrock::protocol::v662::enums::GeneratorType;
use bedrock::protocol::v662::enums::PlayerPermissionLevel;
use bedrock::protocol::v662::enums::SpawnBiomeType;
use bedrock::protocol::v662::packets::ChunkRadiusUpdatedPacket;
use bedrock::protocol::v662::packets::DimensionDataPacket;
use bedrock::protocol::v662::packets::RequestChunkRadiusPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::BaseGameVersion;
use bedrock::protocol::v662::types::EduSharedUriResource;
use bedrock::protocol::v662::types::Experiments;
use bedrock::protocol::v662::types::NetworkPermissions;
use bedrock::protocol::v662::types::SpawnSettings;
use bedrock::protocol::v712::packets::JigsawStructureDataPacket;
use bedrock::protocol::v818::types::SyncedPlayerMovementSettings;
use bedrock::protocol::v944::packets::VoxelShapesPacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2168::enums::EducationEditionOffer;
use bedrock::protocol::v2168::packets::BlockProperty;
use bedrock::protocol::v2225::types::DimensionDefinition as NetworkDimensionDefinition;
use bedrock::protocol::v2225::types::DimensionDefinitionGroup;
use bedrock::protocol::v2225::types::DimensionDefinitionGroupType;
use bedrock::protocol::v2225::types::EditorLevelMigrationVersion;
use bedrock::protocol::v2225::types::GameRuleLegacyChanged;
use bedrock::protocol::v2225::types::GameRuleLegacyData;
use bedrock::protocol::v2225::types::GameRuleLegacyType;
use bedrock::protocol::v2225::types::LevelSettings;
use bedrock::protocol::v2259::packets::StartGamePacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Local, Query};
use bevy_ecs::system::{Res, ResMut, SystemParam};
use glam::{IVec3, Vec2, Vec3};
use indexmap::IndexMap;
use nbtx::ValueList;
use tracing::debug;
use uuid::Uuid;

#[derive(SystemParam)]
pub struct SetupParams<'w, 's> {
    sessions: Query<'w, 's, (&'static mut Session, Option<&'static mut JoinState>, Has<PlayerPrefetch>)>,
    waiting: Local<'s, Vec<Entity>>,
    server_state: ResMut<'w, ServerState>,
    items: Res<'w, ItemRegistry>,
    blocks: Res<'w, BlockRegistry>,
    levels: Levels<'w, 's>,
    level: Dimensions<'w, 's>,
    dimensions: Res<'w, DimensionRegistry>,
    properties: Option<Res<'w, ActorPropertyRegistry>>,
    actors: Option<Res<'w, ActorRegistry>>,
    states: LevelStates<'w, 's>,
    config: Res<'w, MovementConfig>,
    state_reader: MessageReader<'w, 's, SessionStateChanged>,
    commands: Commands<'w, 's>,
}

pub fn on_enter_setup(params: SetupParams) {
    let SetupParams {
        mut sessions,
        mut waiting,
        mut server_state,
        items,
        blocks,
        levels,
        level,
        dimensions,
        properties,
        actors,
        states,
        config,
        mut state_reader,
        mut commands,
    } = params;

    let entered = state_reader.read().filter(|ev| ev.to == SessionState::Setup).map(|ev| ev.entity);
    let candidates: Vec<Entity> = std::mem::take(&mut *waiting).into_iter().chain(entered).collect();
    for entity in candidates {
        let Ok((mut session, stored, loading)) = sessions.get_mut(entity) else {
            continue;
        };
        if loading {
            waiting.push(entity);
            continue;
        }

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
            spawn,
            effects,
            experience,
            data,
        } = {
            let default_gamemode = Gamemode::from_id(states.default().default_gamemode).unwrap_or_default();
            let fresh = JoinState::fresh(levels.default(), default_gamemode);
            match stored {
                Some(mut stored) => std::mem::replace(&mut *stored, fresh),
                None => fresh,
            }
        };
        if !dimensions.is_empty() {
            session.send_immediate(BedrockProtocol::DimensionDataPacket(
                DimensionDataPacket {
                    dimension_definition_group: dimension_definition_group(&dimensions),
                }
                .into(),
            ));
        }
        let world_state = states.state_or_default(dimension);
        let sent_level = states.level_of(dimension).unwrap_or(levels.default_entity());
        let enchant_seed = data.stored(ENCHANT_SEED_KEY).unwrap_or_else(EnchantSeed::random);
        send_start_game(
            &actor,
            gamemode,
            world_state,
            position,
            rotation,
            level.network_id(dimension).unwrap_or(dimension.0),
            levels.default().spawn,
            player_properties,
            start_game_block_properties(&blocks),
            config.rewind_history_size(),
            enchant_seed,
            &mut session,
        );
        if let Some(actors) = &actors {
            session.send_immediate(actors.to_packet());
        }
        crate::world::time::send_time(world_state, &mut session);

        if let Some(spawn) = &spawn {
            session.send_immediate(player_spawn_changed(&level, spawn.position, spawn.dimension));
        }

        session.send_immediate(BedrockProtocol::ItemComponentPacket(items.to_packet().into()));

        commands.entity(entity).remove::<JoinState>().insert((
            Player,
            actor,
            Transform { rotation, ..Transform::at(position) },
            dimension,
            SentLevel(sent_level),
            ChunkView { dimension, ..ChunkView::default() },
            gamemode,
            inventory,
            ender_chest,
            health,
            data,
            effects,
            experience,
            enchant_seed,
        ));
        if let Some(spawn) = spawn {
            commands.entity(entity).insert(spawn);
        }
    }
}

fn dimension_definition_group(registry: &DimensionRegistry) -> DimensionDefinitionGroup {
    DimensionDefinitionGroup {
        definitions: registry
            .iter()
            .map(|(name, registered)| DimensionDefinitionGroupType {
                name: name.to_string(),
                dimension_definition: NetworkDimensionDefinition {
                    minimum_y: registered.definition().min_y,
                    height_range: registered.definition().height,
                    generator_type: GeneratorType::Overworld as i32,
                    dimension_type: registered.network_id(),
                    pack_id: Uuid::nil(),
                    default_biome: "plains".to_string(),
                    cloud_height: 192,
                    render_clouds: true,
                },
            })
            .collect(),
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

fn start_game_block_properties(blocks: &BlockRegistry) -> Vec<BlockProperty> {
    blocks
        .client_definitions()
        .iter()
        .map(|definition| BlockProperty {
            block_name: definition.name.clone(),
            block_definition: definition.definition.clone(),
        })
        .collect()
}

fn send_start_game(
    actor: &ActorId,
    gamemode: Gamemode,
    world_state: &WorldState,
    position: Vec3,
    rotation: Vec2,
    network_dimension: i32,
    spawn: IVec3,
    player_properties: std::collections::HashMap<String, nbtx::Value>,
    block_properties: Vec<BlockProperty>,
    rewind_history_size: i32,
    enchant_seed: EnchantSeed,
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
                    dimension: network_dimension,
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
            enchantment_seed: enchant_seed.0,
            block_properties,
            multiplayer_correlation_id: "".to_string(),
            enable_item_stack_net_manager: true,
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
    mut requests: MessageReader<PacketReceived<RequestChunkRadiusPacket>>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    cameras: Res<CameraRegistry>,
    properties: Option<Res<ActorPropertyRegistry>>,
    mut state_writer: MessageWriter<SessionStateChanged>,
    mut query: Query<(&mut ChunkView, &mut Session)>,
    server: Res<ServerState>,
) {
    for ev in requests.read() {
        let Ok((mut view, mut session)) = query.get_mut(ev.entity) else {
            continue;
        };
        if session.is_closed() || !matches!(session.get_state(), SessionState::Setup | SessionState::Play) {
            continue;
        }
        if session.get_state() == SessionState::Play {
            view.request_radius(clamp_chunk_radius(ev.packet.chunk_radius, level.view_distance));
            continue;
        }
        handle_request_chunk_radius(&level, &ev.packet, &mut view, &mut session, &items, &recipes, &cameras, properties.as_deref(), &mut state_writer);
    }
    let tick = server.tick();
    for (mut view, mut session) in &mut query {
        if !view.has_due_radius(tick) || session.is_closed() {
            continue;
        }
        if let Some(radius) = view.apply_requested_radius(tick) {
            debug!("RequestChunkRadius: applied={radius}");
            session.send(radius_updated(radius));
        }
    }
}

fn radius_updated(radius: i32) -> BedrockProtocol {
    BedrockProtocol::ChunkRadiusUpdatedPacket(ChunkRadiusUpdatedPacket { chunk_radius: radius }.into())
}

fn clamp_chunk_radius(requested: i32, view_distance: i32) -> i32 {
    requested.clamp(1, view_distance.max(1))
}

fn handle_request_chunk_radius(
    level: &LevelConfig,
    packet: &RequestChunkRadiusPacket,
    view: &mut ChunkView,
    session: &mut Session,
    items: &ItemRegistry,
    recipes: &RecipeRegistry,
    cameras: &CameraRegistry,
    properties: Option<&ActorPropertyRegistry>,
    state_writer: &mut MessageWriter<SessionStateChanged>,
) {
    let radius = clamp_chunk_radius(packet.chunk_radius, level.view_distance);
    debug!("RequestChunkRadius: requested={}, capped={}", packet.chunk_radius, radius);

    view.set_radius(radius);
    session.send(radius_updated(radius));

    if !session.take_first_setup_response() {
        return;
    }

    for packet in properties.map(ActorPropertyRegistry::sync_packets).unwrap_or_default() {
        session.send(packet);
    }

    session.send(BedrockProtocol::BiomeDefinitionListPacket(crate::level::biome::definitions::definition_list().into()));

    session.send(cameras.to_packet());
    session.send(BedrockProtocol::CraftingDataPacket(recipes.to_crafting_packet(items).into()));
    session.send(BedrockProtocol::CreativeContentPacket(items.to_creative_packet().into()));

    session.set_state(SessionState::Play, state_writer);
}

#[cfg(test)]
mod tests {
    use super::{BlockRegistry, DimensionRegistry, clamp_chunk_radius, dimension_definition_group, start_game_block_properties};
    use crate::level::dimension_definition::DimensionDefinition;
    use bedrock::protocol::v2168::packets::BlockProperty;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_vanilla_data::VanillaBlocks;

    fn palette() -> Vec<BlockProperty> {
        let mut world = World::new();
        world.run_system_once(BlockRegistry::init).unwrap();
        start_game_block_properties(world.resource::<BlockRegistry>())
    }

    fn compound_field<'a>(compound: &'a nbtx::Compound, name: &str) -> &'a nbtx::Value {
        compound.iter().find(|(key, _)| AsRef::<[u8]>::as_ref(key) == name.as_bytes()).map(|(_, value)| value).unwrap()
    }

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
        let properties = palette();
        assert_eq!(properties.len(), 125);
        let wool = properties.iter().find(|property| property.block_name == "minecraft:white_wool_stairs").expect("white wool stairs");
        assert!(wool.block_definition.contains_key("vanilla_block_data"));
        assert!(wool.block_definition.contains_key("components"));
    }

    #[test]
    fn the_start_game_palette_from_the_registry_matches_the_vanilla_definitions() {
        let mut reader = chorus_vanilla_data::BLOCK_DEFINITIONS;
        let nbtx::Value::Compound(root) = nbtx::from_be_bytes::<nbtx::Value>(&mut reader).unwrap() else {
            panic!("root compound")
        };
        let nbtx::Value::List(nbtx::ValueList::Compound(entries)) = compound_field(&root, "properties") else {
            panic!("properties list")
        };
        let palette = palette();
        assert_eq!(palette.len(), entries.len());
        for (property, entry) in palette.iter().zip(entries) {
            let nbtx::Value::String(name) = compound_field(entry, "name") else { panic!("name") };
            let nbtx::Value::Compound(definition) = compound_field(entry, "properties") else {
                panic!("definition")
            };
            assert_eq!(property.block_name, name.to_string());
            assert_eq!(property.block_definition.len(), definition.len());
            for (key, value) in definition {
                assert_eq!(property.block_definition.get(&key.to_string()), Some(value), "{name} {key}");
            }
        }
    }

    #[test]
    fn the_dimension_data_lists_every_registered_dimension_with_its_height_and_id() {
        let mut registry = DimensionRegistry::default();
        registry.register("plugin:arena", DimensionDefinition::new(-32, 512)).unwrap();
        registry.register("plugin:hub", DimensionDefinition::NETHER).unwrap();
        let group = dimension_definition_group(&registry);
        let summary: Vec<_> = group
            .definitions
            .iter()
            .map(|entry| {
                let definition = &entry.dimension_definition;
                (entry.name.as_str(), definition.minimum_y, definition.height_range, definition.dimension_type)
            })
            .collect();
        assert_eq!(summary, vec![("plugin:arena", -32, 512, 1000), ("plugin:hub", 0, 128, 1001)]);
    }
}
