use crate::Tick;
use crate::core::config::{LevelConfig, NetworkConfig, PackConfig, PermissionConfig, ServerConfig};
use crate::entity::components::actor_id::ActorId;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::r#impl::flat::{FlatGenerator, FlatLayer};
use crate::level::level::Level;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::login::login_config;
use crate::network::network::Network;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::network::transport::SessionId;
use crate::player::identity::PlayerIdentity;
use crate::player::skin::PlayerAppearance;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::command_registry::CommandRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::resource::ResourcePacks;
use crate::server::ServerState;
use bedrock::network::codec::{UnreadBytes, decode_packets};
use bedrock::network::compression::Compression;
use bedrock::network::encryption::Encryption;
use bedrock::protocol::v662::packets::SetLocalPlayerAsInitializedPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bevy_app::{App, Startup};
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::prelude::{Commands, Entity, IntoScheduleConfigs, Query, Res};
use bevy_ecs::system::RunSystemOnce;
use glam::IVec3;

pub const GROUND_TOP: i32 = 3;

pub struct TestServer {
    app: App,
    next_connection: u64,
}

pub struct FakeClient {
    pub entity: Entity,
}

impl TestServer {
    pub fn new() -> Self {
        let mut app = App::new();
        crate::configure_tick_schedule(&mut app);
        app.add_plugins(chorus_network::NetworkPlugin);
        Network::add_game(&mut app);
        app.insert_resource(ServerConfig::default())
            .insert_resource(NetworkConfig::default())
            .insert_resource(PermissionConfig::default())
            .insert_resource(PackConfig::default())
            .insert_resource(LevelConfig::default())
            .insert_resource(crate::level::world_state::WorldState::default())
            .insert_resource(ServerState::new())
            .init_resource::<ResourcePacks>()
            .add_systems(Startup, (BlockRegistry::init, CommandRegistry::init, ItemRegistry::init, insert_flat_level.after(BlockRegistry::init)));
        app.update();
        Self { app, next_connection: 0 }
    }

    pub fn world(&self) -> &bevy_ecs::world::World {
        self.app.world()
    }

    pub fn world_mut(&mut self) -> &mut bevy_ecs::world::World {
        self.app.world_mut()
    }

    pub fn level(&self) -> &Level {
        self.app.world().resource::<Level>()
    }

    pub fn block_id(&self, identifier: &str) -> i32 {
        self.app
            .world()
            .resource::<BlockRegistry>()
            .get_block_id(identifier)
            .unwrap_or_else(|| panic!("unknown block {identifier}"))
    }

    pub fn tick(&mut self, count: usize) {
        for _ in 0..count {
            self.app.update();
            self.app.world_mut().run_schedule(Tick);
        }
    }

    pub fn connect(&mut self, name: &str) -> FakeClient {
        let client = self.connect_undrained(name);
        client.drain(self);
        client
    }

    pub fn connect_undrained(&mut self, name: &str) -> FakeClient {
        self.next_connection += 1;
        let id = SessionId::new("test", self.next_connection.to_string(), false);
        let (server, network) = (self.app.world().resource::<ServerConfig>(), self.app.world().resource::<NetworkConfig>());
        let login = login_config(server, network, None, &id);
        let limits = network.limits;

        let entity = self.app.world_mut().spawn_empty().id();
        self.app.world_mut().entity_mut(entity).insert((
            Session::new(entity, id, login, &limits),
            PlayerIdentity::new(name.to_string(), format!("{:016}", self.next_connection), None),
            PlayerAppearance::from_client_data(&Default::default()),
        ));

        self.set_state(entity, SessionState::Setup);
        self.tick(1);

        let client = FakeClient { entity };
        let runtime_id = self.app.world().get::<ActorId>(entity).expect("entering setup spawns the player").runtime_id;
        client.send(
            self,
            BedrockProtocol::SetLocalPlayerAsInitializedPacket(
                SetLocalPlayerAsInitializedPacket {
                    player_id: ActorRuntimeID(runtime_id),
                }
                .into(),
            ),
        );
        self.tick(1);

        assert_eq!(self.app.world().get::<Session>(entity).map(Session::get_state), Some(SessionState::Play));
        client
    }

    fn set_state(&mut self, entity: Entity, state: SessionState) {
        self.app
            .world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChangedMessage>| {
                sessions.get_mut(entity).expect("session exists").set_state(state.clone(), &mut writer);
            })
            .expect("state change system runs");
    }
}

impl FakeClient {
    pub fn send(&self, server: &mut TestServer, packet: BedrockProtocol) {
        server
            .app
            .world_mut()
            .resource_mut::<Messages<PacketReceivedMessage>>()
            .write(PacketReceivedMessage { entity: self.entity, packet });
    }

    pub fn drain(&self, server: &mut TestServer) -> Vec<BedrockProtocol> {
        let max_batch_size = server.app.world().resource::<NetworkConfig>().max_batch_size;
        let batches = server.app.world_mut().get_mut::<Session>(self.entity).expect("session exists").take_outgoing();

        batches
            .into_iter()
            .flat_map(|batch| {
                decode_packets(batch.data, None::<&Compression>, None::<&mut Encryption>, max_batch_size, UnreadBytes::default())
                    .expect("queued packets decode")
                    .into_iter()
                    .map(|(_, packet)| packet)
            })
            .collect()
    }

    pub fn disconnect(&self, server: &mut TestServer) {
        server.app.world_mut().get_mut::<Session>(self.entity).expect("session exists").close(None);
        server.tick(1);
        server.app.world_mut().despawn(self.entity);
    }
}

fn insert_flat_level(mut commands: Commands, blocks: Res<BlockRegistry>) {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);

    crate::level::heightmap::install(&blocks);
    let mut level = Level::in_memory("test", 0);
    level.spawn = IVec3::new(0, GROUND_TOP + 1, 0);
    let dimension = level.insert_dimension(
        DimensionType::Overworld,
        FlatGenerator {
            layers: vec![
                FlatLayer {
                    block_id: id("minecraft:stone"),
                    height: GROUND_TOP as u32,
                },
                FlatLayer {
                    block_id: id("minecraft:grass_block"),
                    height: 1,
                },
            ],
            biome: 1,
            air_id: id("minecraft:air"),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        },
    );
    dimension.request_chunk(0, 0);
    while dimension.tick().is_empty() {
        std::thread::yield_now();
    }
    commands.insert_resource(level);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::liquid_detection_component::LiquidType;
    use crate::block::tick::vanilla::liquid as vanilla_liquid;
    use crate::chat::{CancelChat, ChatEdit, ChatRequest, ChatSet};
    use crate::command::command_definition::CommandDefinition;
    use crate::command::dispatch::{CancelCommand, CommandExecutedMessage, CommandRequest, CommandSet};
    use crate::entity::components::transform::Transform;
    use crate::item::item_stack::ItemStack;
    use crate::player::PlayerFlags;
    use crate::player::block_break::BlockBreaking;
    use crate::player::chunk_view::ChunkView;
    use crate::player::effect::{ActiveEffect, EffectKind, Effects};
    use crate::player::gamemode::Gamemode;
    use crate::player::inventory::Inventory;
    use crate::player::inventory::PlayerInventory;
    use crate::player::spawn::SpawnPoint;
    use crate::registry::command_registry::CommandResult;
    use crate::registry::item_registry::ItemRegistry;
    use crate::world::container::{
        CHEST_SIZE, CONTAINER_WINDOW, ChestPair, ContainerKey, ContainerStore, DOUBLE_CHEST_SIZE, OpenContainer, chest_pair, container_from_nbt, container_kind, container_to_nbt,
    };
    use bedrock::protocol::ProtoVersionPackets;
    use bedrock::protocol::v662::enums::SpawnPositionType;
    use bedrock::protocol::v662::enums::{ActorFlags, ContainerID, PlayerActionType, TextProcessingEventOrigin};
    use bedrock::protocol::v662::packets::{ItemStackRequestPacket, PlayerActionPacket, RequestsEntry};
    use bedrock::protocol::v685::packets::ContainerClosePacket;
    use bedrock::protocol::v729::types::FullContainerName;
    use bedrock::protocol::v898::packets::AnimatePacketAction;
    use bedrock::protocol::v924::enums::{ActorDataIDs, TextPacketType};
    use bedrock::protocol::v944::types::NetworkBlockPosition;
    use bedrock::protocol::v975::packets::MobEquipmentPacket;
    use bedrock::protocol::v2168::enums::{DataItemType, ItemStackNetResult};
    use bedrock::protocol::v2168::types::ItemStackRequestSlotInfo;
    use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType, ItemStackRequestActionType};
    use bedrock::protocol::v2225::packets::AnimatePacket;
    use bevy_ecs::message::{MessageReader, MessageWriter};
    use bevy_ecs::schedule::IntoScheduleConfigs;
    use glam::Vec3;

    #[derive(bevy_ecs::prelude::Resource)]
    struct ProbeRan;

    type TextPacket = <BedrockProtocol as ProtoVersionPackets>::TextPacket;

    const FACE_UP: i32 = 1;

    fn chat_packet(message: &str) -> BedrockProtocol {
        BedrockProtocol::TextPacket(
            TextPacket {
                localize: false,
                message_type: TextPacketType::Chat {
                    player_name: String::new(),
                    message: message.to_string(),
                },
                sender_xuid: String::new(),
                platform_id: String::new(),
                filtered_message: None,
            }
            .into(),
        )
    }

    fn equip_packet(client_runtime_id: u64, slot: i8, block_runtime_id: i32) -> BedrockProtocol {
        let item = ItemStack {
            id: 1,
            count: 1,
            meta: 0,
            data: None,
            block_runtime_id,
        };
        BedrockProtocol::MobEquipmentPacket(
            MobEquipmentPacket {
                target_runtime_id: ActorRuntimeID(client_runtime_id),
                item: item.to_descriptor(None),
                slot,
                selected_slot: slot,
                container_id: ContainerID::INVENTORY,
            }
            .into(),
        )
    }

    fn give(server: &mut TestServer, client: &FakeClient, slot: usize, block_runtime_id: i32) {
        let stack = ItemStack {
            id: 1,
            count: 64,
            meta: 0,
            data: None,
            block_runtime_id,
        };
        server.world_mut().get_mut::<PlayerInventory>(client.entity).unwrap().main_mut().set(slot, stack);
    }

    fn action_packet(client_runtime_id: u64, action: PlayerActionType, position: IVec3, face: i32) -> BedrockProtocol {
        let block_position = NetworkBlockPosition {
            x: position.x,
            y: position.y,
            z: position.z,
        };
        BedrockProtocol::PlayerActionPacket(
            PlayerActionPacket {
                player_runtime_id: ActorRuntimeID(client_runtime_id),
                action,
                block_position: block_position.clone(),
                result_pos: block_position,
                face,
            }
            .into(),
        )
    }

    fn runtime_id(server: &TestServer, client: &FakeClient) -> u64 {
        server.world().get::<ActorId>(client.entity).expect("player has an actor id").runtime_id
    }

    fn chat_lines(packets: &[BedrockProtocol]) -> Vec<(String, String)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::TextPacket(text) => match &text.message_type {
                    TextPacketType::Chat { player_name, message } => Some((player_name.clone(), message.clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    fn translations(packets: &[BedrockProtocol]) -> Vec<(String, Vec<String>)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::TextPacket(text) => match &text.message_type {
                    TextPacketType::Translate { message, parameter_list } => Some((message.clone(), parameter_list.clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    fn weather_events(packets: &[BedrockProtocol]) -> Vec<(i32, i32)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::LevelEventPacket(event) if (3001..=3004).contains(&event.event_id) => Some((event.event_id, event.data)),
                _ => None,
            })
            .collect()
    }

    fn run_command(server: &mut TestServer, client: &FakeClient, line: &str) {
        server
            .world_mut()
            .entity_mut(client.entity)
            .insert(crate::command::permission::CommandPermission(chorus_core::permission::PermissionLevel::Operator));
        server
            .world_mut()
            .resource_mut::<Messages<crate::command::dispatch::CommandRequestedMessage>>()
            .write(crate::command::dispatch::CommandRequestedMessage {
                entity: client.entity,
                line: line.to_string(),
            });
        server.tick(1);
    }

    const START_RAINING: i32 = 3001;
    const START_THUNDERSTORM: i32 = 3002;
    const STOP_RAINING: i32 = 3003;
    const STOP_THUNDERSTORM: i32 = 3004;

    #[test]
    fn weather_command_fades_rain_in_and_out_for_every_client() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "weather rain 5000");
        server.tick(120);
        let state = *server.world().resource::<crate::level::world_state::WorldState>();
        assert!(state.weather.is_raining() && !state.weather.is_thundering());
        assert_eq!(state.weather.rain_level, 1.0);

        for client in [&alice, &bob] {
            let events = weather_events(&client.drain(&mut server));
            assert!(events.len() > 5 && events.len() <= 21, "{} events", events.len());
            assert!(events.iter().all(|(id, _)| *id == START_RAINING));
            assert!(events.windows(2).all(|pair| pair[0].1 < pair[1].1));
            assert_eq!(events.last(), Some(&(START_RAINING, 65535)));
        }

        run_command(&mut server, &alice, "weather clear");
        server.tick(120);
        let events = weather_events(&bob.drain(&mut server));
        assert_eq!(events.last(), Some(&(STOP_RAINING, 0)));
        assert_eq!(server.world().resource::<crate::level::world_state::WorldState>().weather.rain_level, 0.0);
    }

    #[test]
    fn thunder_command_starts_rain_and_thunder() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "weather thunder 5000");
        server.tick(120);
        let events = weather_events(&alice.drain(&mut server));
        assert!(events.contains(&(START_RAINING, 65535)));
        assert!(events.contains(&(START_THUNDERSTORM, 65535)));

        run_command(&mut server, &alice, "weather clear");
        server.tick(120);
        let events = weather_events(&alice.drain(&mut server));
        assert!(events.contains(&(STOP_RAINING, 0)));
        assert!(events.contains(&(STOP_THUNDERSTORM, 0)));
    }

    #[test]
    fn invalid_weather_duration_is_rejected() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "weather rain 0");
        server.tick(5);
        assert!(!server.world().resource::<crate::level::world_state::WorldState>().weather.is_raining());
    }

    fn changed_rules(packets: &[BedrockProtocol]) -> Vec<(String, String)> {
        use bedrock::protocol::v844::types::Type;
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::GameRulesChangedPacket(changed) => Some(changed.rules_data.rules_list.iter().map(|rule| {
                    let value = match &rule.rule_type {
                        Type::Bool(value) => value.to_string(),
                        Type::Int(value) => value.to_string(),
                        Type::Float(value) => value.to_string(),
                    };
                    (rule.rule_name.clone(), value)
                })),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn world_state(server: &TestServer) -> crate::level::world_state::WorldState {
        *server.world().resource::<crate::level::world_state::WorldState>()
    }

    #[test]
    fn gamerule_sets_a_rule_tells_every_client_and_replies_with_the_vanilla_key() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "gamerule keepinventory true");
        assert!(world_state(&server).rules.keep_inventory);
        let from_alice = alice.drain(&mut server);
        assert_eq!(changed_rules(&from_alice), vec![("keepinventory".to_owned(), "true".to_owned())]);
        assert_eq!(
            translations(&from_alice),
            vec![("commands.gamerule.success".to_owned(), vec!["keepinventory".to_owned(), "true".to_owned()])]
        );
        assert_eq!(changed_rules(&bob.drain(&mut server)), vec![("keepinventory".to_owned(), "true".to_owned())]);

        run_command(&mut server, &alice, "gamerule randomtickspeed 9");
        assert_eq!(world_state(&server).rules.random_tick_speed, 9);
        assert_eq!(changed_rules(&bob.drain(&mut server)), vec![("randomtickspeed".to_owned(), "9".to_owned())]);
        alice.drain(&mut server);
    }

    #[test]
    fn gamerule_without_a_value_queries_and_leaves_clients_alone() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);
        bob.drain(&mut server);

        run_command(&mut server, &alice, "gamerule pvp");
        let replies = alice.drain(&mut server);
        assert_eq!(translations(&replies), vec![("commands.gamerule.query".to_owned(), vec!["pvp".to_owned(), "true".to_owned()])]);
        assert!(changed_rules(&replies).is_empty());
        assert!(changed_rules(&bob.drain(&mut server)).is_empty());
    }

    #[test]
    fn gamerule_rejects_bad_values_and_unknown_rules() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        let before = world_state(&server);
        bob.drain(&mut server);

        for line in ["gamerule keepinventory maybe", "gamerule randomtickspeed true", "gamerule randomtickspeed -4", "gamerule nonsense true"] {
            run_command(&mut server, &alice, line);
        }
        assert_eq!(world_state(&server).rules, before.rules);
        assert!(changed_rules(&bob.drain(&mut server)).is_empty());
    }

    #[test]
    fn locking_the_daylight_cycle_with_gamerule_stops_the_clock() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "gamerule dodaylightcycle false");
        let frozen = world_state(&server).time;
        server.tick(5);
        assert_eq!(world_state(&server).time, frozen);
        assert!(!world_state(&server).daylight_cycle);
    }

    #[test]
    fn difficulty_command_updates_the_world_and_every_client() {
        use crate::level::world_state::Difficulty;
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "difficulty hard");
        assert_eq!(world_state(&server).difficulty, Difficulty::Hard);
        for client in [&alice, &bob] {
            let difficulties: Vec<u32> = client
                .drain(&mut server)
                .iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::SetDifficultyPacket(packet) => Some(packet.difficulty),
                    _ => None,
                })
                .collect();
            assert_eq!(difficulties, vec![3]);
        }

        run_command(&mut server, &alice, "difficulty 0");
        assert_eq!(world_state(&server).difficulty, Difficulty::Peaceful);
        run_command(&mut server, &alice, "difficulty 7");
        assert_eq!(world_state(&server).difficulty, Difficulty::Peaceful);
    }

    #[test]
    fn default_gamemode_only_applies_to_players_who_join_afterwards() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        assert_eq!(server.world().get::<Gamemode>(alice.entity), Some(&Gamemode::Survival));
        alice.drain(&mut server);

        run_command(&mut server, &alice, "defaultgamemode creative");
        assert_eq!(world_state(&server).default_gamemode, Gamemode::Creative.id());
        assert!(alice.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::SetDefaultGameTypePacket(_))));
        assert_eq!(server.world().get::<Gamemode>(alice.entity), Some(&Gamemode::Survival));

        let bob = server.connect("Bob");
        assert_eq!(server.world().get::<Gamemode>(bob.entity), Some(&Gamemode::Creative));
    }

    #[test]
    fn toggledownfall_flips_between_clear_and_rain() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");

        run_command(&mut server, &alice, "toggledownfall");
        assert!(world_state(&server).weather.is_raining());
        server.tick(120);
        assert!(weather_events(&alice.drain(&mut server)).contains(&(START_RAINING, 65535)));

        run_command(&mut server, &alice, "toggledownfall");
        assert!(!world_state(&server).weather.is_raining());
        server.tick(120);
        assert!(weather_events(&alice.drain(&mut server)).contains(&(STOP_RAINING, 0)));
    }

    #[test]
    fn setworldspawn_moves_the_spawn_and_tells_every_client() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "setworldspawn 10 70 -5");
        assert_eq!(server.level().spawn, IVec3::new(10, 70, -5));
        for client in [&alice, &bob] {
            let spawns: Vec<IVec3> = client
                .drain(&mut server)
                .iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::SetSpawnPositionPacket(packet) => Some(IVec3::new(packet.block_position.x, packet.block_position.y, packet.block_position.z)),
                    _ => None,
                })
                .collect();
            assert_eq!(spawns, vec![IVec3::new(10, 70, -5)]);
        }

        run_command(&mut server, &alice, "setworldspawn");
        assert_eq!(server.level().spawn, IVec3::new(0, GROUND_TOP + 1, 0));
    }

    fn player_spawn_packets(packets: &[BedrockProtocol]) -> Vec<(IVec3, i32)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::SetSpawnPositionPacket(packet) if matches!(packet.spawn_position_type, SpawnPositionType::PlayerRespawn) => {
                    Some((IVec3::new(packet.block_position.x, packet.block_position.y, packet.block_position.z), packet.dimension_type))
                }
                _ => None,
            })
            .collect()
    }

    fn respawn(server: &mut TestServer, client: &FakeClient) {
        server.world_mut().entity_mut(client.entity).insert(crate::player::health::Dead);
        server.world_mut().write_message(crate::player::health::RespawnRequestMessage { entity: client.entity });
        server.tick(1);
    }

    fn feet(server: &TestServer, client: &FakeClient) -> glam::Vec3 {
        server.world().get::<Transform>(client.entity).unwrap().position - glam::Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0)
    }

    #[test]
    fn spawnpoint_command_sets_the_point_and_tells_the_client() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);
        bob.drain(&mut server);
        assert!(server.world().get::<SpawnPoint>(alice.entity).is_none());

        run_command(&mut server, &alice, "spawnpoint Alice 20 71 -4");
        assert_eq!(
            server.world().get::<SpawnPoint>(alice.entity),
            Some(&SpawnPoint {
                dimension: 0,
                position: IVec3::new(20, 71, -4),
                forced: true
            })
        );
        assert_eq!(player_spawn_packets(&alice.drain(&mut server)), vec![(IVec3::new(20, 71, -4), 0)]);
        assert!(player_spawn_packets(&bob.drain(&mut server)).is_empty());
        assert!(server.world().get::<SpawnPoint>(bob.entity).is_none());
        assert_eq!(server.level().spawn, IVec3::new(0, GROUND_TOP + 1, 0));

        run_command(&mut server, &alice, "spawnpoint Bob 1 2 3");
        assert_eq!(server.world().get::<SpawnPoint>(bob.entity).unwrap().position, IVec3::new(1, 2, 3));
        assert_eq!(player_spawn_packets(&bob.drain(&mut server)), vec![(IVec3::new(1, 2, 3), 0)]);
        assert_eq!(server.world().get::<SpawnPoint>(alice.entity).unwrap().position, IVec3::new(20, 71, -4));

        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().position = glam::Vec3::new(5.5, 40.0 + crate::player::PLAYER_EYE_HEIGHT, 6.5);
        run_command(&mut server, &alice, "spawnpoint");
        assert_eq!(server.world().get::<SpawnPoint>(alice.entity).unwrap().position, IVec3::new(5, 40, 6));
    }

    #[test]
    fn respawn_uses_the_player_spawn_and_falls_back_to_the_world_spawn() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let world_spawn = server.level().spawn.as_vec3() + glam::Vec3::new(0.5, 0.0, 0.5);

        respawn(&mut server, &alice);
        assert_eq!(feet(&server, &alice), world_spawn);

        run_command(&mut server, &alice, "spawnpoint Alice 30 80 -12");
        respawn(&mut server, &alice);
        assert_eq!(feet(&server, &alice), glam::Vec3::new(30.5, 80.0, -11.5));

        server.world_mut().entity_mut(alice.entity).insert(SpawnPoint {
            dimension: 9,
            position: IVec3::new(30, 80, -12),
            forced: true,
        });
        respawn(&mut server, &alice);
        assert_eq!(feet(&server, &alice), world_spawn);
        assert_eq!(server.world().get::<crate::level::DimensionId>(alice.entity), Some(&crate::level::DimensionId(0)));
    }

    #[test]
    fn time_command_sets_adds_and_queries() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "gamerule dodaylightcycle false");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "time set noon");
        assert_eq!(world_state(&server).time, 6000);
        run_command(&mut server, &alice, "time add 20000");
        assert_eq!(world_state(&server).time, 2000);
        run_command(&mut server, &alice, "time set 500");
        assert_eq!(world_state(&server).time, 500);
        run_command(&mut server, &alice, "time set -1");
        assert_eq!(world_state(&server).time, 500);

        alice.drain(&mut server);
        run_command(&mut server, &alice, "time query daytime");
        let reply = alice.drain(&mut server).iter().find_map(|packet| match packet {
            BedrockProtocol::TextPacket(text) => match &text.message_type {
                TextPacketType::SystemMessage(message) => Some(message.clone()),
                _ => None,
            },
            _ => None,
        });
        assert_eq!(reply.as_deref(), Some("The time is 500"));
    }

    #[test]
    fn players_joining_during_rain_are_told_about_it() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let early = server.connect_undrained("Early");
        assert!(weather_events(&early.drain(&mut server)).is_empty());
        run_command(&mut server, &alice, "weather thunder 5000");
        server.tick(120);

        let bob = server.connect_undrained("Bob");
        let events = weather_events(&bob.drain(&mut server));
        assert!(events.contains(&(START_RAINING, 65535)));
        assert!(events.contains(&(START_THUNDERSTORM, 65535)));
    }

    fn block_updates(packets: &[BedrockProtocol]) -> Vec<(IVec3, u32)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::UpdateBlockPacket(update) => Some((IVec3::new(update.block_position.x, update.block_position.y, update.block_position.z), update.block_runtime_id)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn connecting_reaches_play_with_the_initial_packets_queued() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");

        assert_eq!(server.world().get::<Session>(alice.entity).map(Session::get_state), Some(SessionState::Play));
        assert!(alice.drain(&mut server).is_empty());
        assert!(server.world().get::<PlayerInventory>(alice.entity).is_some());
    }

    #[test]
    fn a_session_that_overflows_its_outgoing_queue_is_closed() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let cap = server.world().resource::<NetworkConfig>().limits.max_outgoing_queue;

        server.world_mut().get_mut::<Session>(alice.entity).expect("session exists").send(chat_packet(&"x".repeat(cap + 1)));

        let packets = alice.drain(&mut server);
        assert!(server.world().get::<Session>(alice.entity).is_some_and(Session::is_closed));
        assert_eq!(packets.len(), 1, "{packets:?}");
        assert!(matches!(packets[0], BedrockProtocol::DisconnectPacket(_)));
    }

    #[test]
    fn joining_is_announced_to_players_already_online() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        let _bob = server.connect("Bob");
        server.tick(1);

        let announced = translations(&alice.drain(&mut server));
        assert!(announced.contains(&("§e%multiplayer.player.joined".to_string(), vec!["Bob".to_string()])), "{announced:?}");
    }

    #[test]
    fn chat_reaches_every_player() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);
        bob.drain(&mut server);

        alice.send(&mut server, chat_packet("  hello there  "));
        server.tick(1);

        let expected = vec![("Alice".to_string(), "hello there".to_string())];
        assert_eq!(chat_lines(&bob.drain(&mut server)), expected);
        assert_eq!(chat_lines(&alice.drain(&mut server)), expected);
    }

    fn system_lines(packets: &[BedrockProtocol]) -> Vec<String> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::TextPacket(text) => match &text.message_type {
                    TextPacketType::SystemMessage(message) => Some(message.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    fn veto_chat_containing_spam(mut requests: MessageReader<ChatRequest>, mut cancel: MessageWriter<CancelChat>) {
        for request in requests.read().filter(|request| request.text.contains("spam")) {
            cancel.write(CancelChat {
                id: request.id,
                reason: Some("no spam".to_string()),
            });
        }
    }

    fn shout_chat(mut requests: MessageReader<ChatRequest>, mut edits: MessageWriter<ChatEdit>) {
        for request in requests.read() {
            edits.write(ChatEdit {
                id: request.id,
                text: request.text.to_uppercase(),
            });
        }
    }

    fn veto_probe_command(mut requests: MessageReader<CommandRequest>, mut cancel: MessageWriter<CancelCommand>) {
        for request in requests.read().filter(|request| request.line.starts_with("probe")) {
            cancel.write(CancelCommand {
                id: request.id,
                reason: Some("§cblocked".to_string()),
            });
        }
    }

    #[test]
    fn cancelled_chat_is_not_broadcast_and_tells_the_sender() {
        let mut server = TestServer::new();
        server.app.add_systems(crate::Tick, veto_chat_containing_spam.in_set(ChatSet::Resolve));
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);
        bob.drain(&mut server);

        alice.send(&mut server, chat_packet("buy spam"));
        alice.send(&mut server, chat_packet("hello"));
        server.tick(1);

        let expected = vec![("Alice".to_string(), "hello".to_string())];
        assert_eq!(chat_lines(&bob.drain(&mut server)), expected);
        let alice_packets = alice.drain(&mut server);
        assert_eq!(chat_lines(&alice_packets), expected);
        assert_eq!(system_lines(&alice_packets), vec!["no spam".to_string()]);
    }

    #[test]
    fn chat_edits_rewrite_the_broadcast_text() {
        let mut server = TestServer::new();
        server.app.add_systems(crate::Tick, shout_chat.in_set(ChatSet::Resolve));
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);
        bob.drain(&mut server);

        alice.send(&mut server, chat_packet("hello"));
        server.tick(1);

        assert_eq!(chat_lines(&bob.drain(&mut server)), vec![("Alice".to_string(), "HELLO".to_string())]);
    }

    #[test]
    fn cancelled_command_is_not_executed_and_sender_gets_the_reason() {
        let mut server = TestServer::new();
        server
            .world_mut()
            .resource_mut::<CommandRegistry>()
            .register_dynamic(CommandDefinition::new("probe", "probe", |context, _| {
                context.world_mut().insert_resource(ProbeRan);
                Ok(())
            }));
        server.app.add_systems(crate::Tick, veto_probe_command.in_set(CommandSet::Resolve));
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "probe");

        assert!(!server.world().contains_resource::<ProbeRan>());
        assert_eq!(system_lines(&alice.drain(&mut server)), vec!["§cblocked".to_string()]);
        let executed: Vec<_> = server
            .world()
            .resource::<Messages<CommandExecutedMessage>>()
            .iter_current_update_messages()
            .map(|message| message.result.clone())
            .collect();
        assert_eq!(executed, vec![CommandResult::Cancelled(Some("§cblocked".to_string()))]);
    }

    #[test]
    fn executed_command_reports_its_result() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "nosuchcommand");

        let executed: Vec<_> = server
            .world()
            .resource::<Messages<CommandExecutedMessage>>()
            .iter_current_update_messages()
            .map(|message| message.result.clone())
            .collect();
        assert_eq!(executed, vec![CommandResult::Unknown]);
    }

    #[test]
    fn creative_player_places_then_breaks_a_block() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let stone = server.block_id("minecraft:stone");
        let air = server.block_id("minecraft:air");
        let target = IVec3::new(0, GROUND_TOP + 1, 0);
        let runtime = runtime_id(&server, &alice);
        alice.drain(&mut server);
        bob.drain(&mut server);

        give(&mut server, &alice, 0, stone);
        alice.send(&mut server, equip_packet(runtime, 0, stone));
        use_item_on(&mut server, &alice, target - IVec3::Y, FACE_UP, Some(0));
        server.tick(1);

        assert_eq!(server.level().get_block(0, target.x, target.y, target.z, 0), Some(stone));
        assert_eq!(block_updates(&bob.drain(&mut server)), vec![(target, stone as u32)]);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, target, FACE_UP));
        server.tick(1);

        assert_eq!(server.level().get_block(0, target.x, target.y, target.z, 0), Some(air));
        assert_eq!(block_updates(&bob.drain(&mut server)), vec![(target, air as u32)]);
    }

    fn ticks_to_finish_break(tool: Option<&str>) -> usize {
        ticks_to_finish_break_with(tool, None)
    }

    fn ticks_to_finish_break_with(tool: Option<&str>, effect: Option<(EffectKind, u8)>) -> usize {
        ticks_to_finish_break_using(tool, effect, 0)
    }

    fn ticks_to_finish_break_using(tool: Option<&str>, effect: Option<(EffectKind, u8)>, efficiency: u16) -> usize {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Survival);
        if let Some((kind, amplifier)) = effect {
            server.world_mut().get_mut::<Effects>(alice.entity).unwrap().set(kind, ActiveEffect::new(amplifier, 10_000));
        }
        let runtime = runtime_id(&server, &alice);
        let target = IVec3::new(0, GROUND_TOP, 0);

        if let Some(identifier) = tool {
            let id = server.world().resource::<ItemRegistry>().get(identifier).expect("tool item exists");
            let mut stack = ItemStack {
                id,
                count: 1,
                meta: 0,
                block_runtime_id: 0,
                data: None,
            };
            stack.edit_data(|data| {
                if efficiency > 0 {
                    data.enchant(crate::item::item_data::enchantment::EFFICIENCY, efficiency);
                }
            });
            server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, stack);
        }

        alice.send(&mut server, action_packet(runtime, PlayerActionType::StartDestroyBlock, target, FACE_UP));
        for ticks in 1..=400 {
            server.tick(1);
            if server.world().get::<BlockBreaking>(alice.entity).unwrap().current.is_none() {
                return ticks;
            }
        }
        usize::MAX
    }

    #[test]
    fn shovel_digs_grass_faster_than_a_bare_hand() {
        let by_hand = ticks_to_finish_break(None);
        let by_shovel = ticks_to_finish_break(Some("minecraft:stone_shovel"));
        let by_pickaxe = ticks_to_finish_break(Some("minecraft:stone_pickaxe"));

        assert!(by_hand < 400);
        assert!(by_shovel < by_hand, "{by_shovel} vs {by_hand}");
        assert_eq!(by_pickaxe, by_hand);
    }

    #[test]
    fn adventure_player_cannot_edit_blocks() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Adventure);
        let stone = server.block_id("minecraft:stone");
        let target = IVec3::new(0, GROUND_TOP + 1, 0);
        let runtime = runtime_id(&server, &alice);

        give(&mut server, &alice, 0, stone);
        alice.send(&mut server, equip_packet(runtime, 0, stone));
        use_item_on(&mut server, &alice, target - IVec3::Y, FACE_UP, Some(0));
        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, target - IVec3::Y, FACE_UP));
        server.tick(1);

        let grass = server.block_id("minecraft:grass_block");
        assert_eq!(server.level().get_block(0, target.x, target.y, target.z, 0), Some(server.block_id("minecraft:air")));
        assert_eq!(server.level().get_block(0, target.x, target.y - 1, target.z, 0), Some(grass));
    }

    #[test]
    fn equipping_selects_the_slot_and_rejects_bad_ones() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let stone = server.block_id("minecraft:stone");
        let runtime = runtime_id(&server, &alice);
        alice.drain(&mut server);

        give(&mut server, &alice, 3, stone);
        alice.send(&mut server, equip_packet(runtime, 3, stone));
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.held_slot(), 3);
        assert_eq!(inventory.held_item().block_runtime_id, stone);
        alice.drain(&mut server);

        alice.send(&mut server, equip_packet(runtime, 12, stone));
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.held_slot(), 3);
        let corrections = alice.drain(&mut server);
        assert!(
            corrections
                .iter()
                .any(|packet| matches!(packet, BedrockProtocol::MobEquipmentPacket(packet) if packet.selected_slot == 3))
        );

        alice.send(&mut server, equip_packet(runtime, 5, 123_456_789));
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert!(inventory.main().get(5).unwrap().is_empty());
    }

    #[test]
    fn leaving_is_announced_to_the_remaining_players() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        alice.drain(&mut server);

        bob.disconnect(&mut server);
        server.tick(1);

        let announced = translations(&alice.drain(&mut server));
        assert_eq!(announced, vec![("§e%multiplayer.player.left".to_string(), vec!["Bob".to_string()])]);
    }

    fn stack_of(server: &TestServer, identifier: &str, count: u16) -> ItemStack {
        ItemStack {
            id: server.world().resource::<ItemRegistry>().get(identifier).unwrap(),
            count,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        }
    }

    fn use_item(server: &mut TestServer, client: &FakeClient, kind: crate::network::handler::item_use::ItemUseKind) {
        server
            .world_mut()
            .resource_mut::<Messages<crate::network::handler::item_use::ItemUseMessage>>()
            .write(crate::network::handler::item_use::ItemUseMessage { entity: client.entity, kind });
    }

    fn set_food(server: &mut TestServer, client: &FakeClient, food: f32) {
        *server.world_mut().get_mut::<crate::player::hunger::Hunger>(client.entity).unwrap() = crate::player::hunger::Hunger::restored(Some(food), Some(0.0), Some(0.0));
    }

    fn food_of_player(server: &TestServer, client: &FakeClient) -> (f32, f32) {
        let hunger = server.world().get::<crate::player::hunger::Hunger>(client.entity).unwrap();
        (hunger.food, hunger.saturation)
    }

    #[test]
    fn eating_consumes_one_item_after_the_eat_duration() {
        use crate::network::handler::item_use::ItemUseKind;

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bread = stack_of(&server, "minecraft:bread", 2);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, bread);
        set_food(&mut server, &alice, 10.0);

        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(crate::player::food::EAT_TICKS as usize - 1);
        assert_eq!(food_of_player(&server, &alice), (10.0, 0.0));
        alice.drain(&mut server);

        server.tick(1);
        assert_eq!(food_of_player(&server, &alice), (15.0, 6.0));
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().count, 1);
        assert!(alice.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::InventoryContentPacket(_))));

        server.tick(40);
        assert_eq!(food_of_player(&server, &alice), (15.0, 6.0));
    }

    #[test]
    fn eating_is_cancelled_by_releasing_or_changing_slot_and_refused_when_full_or_creative() {
        use crate::network::handler::item_use::ItemUseKind;

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bread = stack_of(&server, "minecraft:bread", 1);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, bread);
        let runtime = runtime_id(&server, &alice);

        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(40);
        assert_eq!(food_of_player(&server, &alice), (20.0, 5.0));
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().count, 1);

        set_food(&mut server, &alice, 10.0);
        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(10);
        use_item(&mut server, &alice, ItemUseKind::Release);
        server.tick(40);
        assert_eq!(food_of_player(&server, &alice).0, 10.0);

        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(10);
        alice.send(&mut server, equip_packet(runtime, 1, 0));
        server.tick(1);
        alice.send(&mut server, equip_packet(runtime, 0, 0));
        server.tick(40);
        assert_eq!(food_of_player(&server, &alice).0, 10.0);
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().count, 1);

        *server.world_mut().get_mut::<Gamemode>(alice.entity).unwrap() = Gamemode::Creative;
        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(40);
        assert_eq!(food_of_player(&server, &alice).0, 10.0);
    }

    fn kill(server: &mut TestServer, client: &FakeClient) {
        let id = server.world_mut().resource_mut::<crate::player::health::DamageIds>().allocate();
        server.world_mut().write_message(crate::player::health::DamageRequest {
            id,
            entity: client.entity,
            amount: 0.0,
            source: crate::player::health::DamageSource::Kill,
        });
        server.tick(2);
    }

    fn fill_inventory(server: &mut TestServer, client: &FakeClient) {
        let (bread, helmet, shield) = (
            stack_of(server, "minecraft:bread", 3),
            stack_of(server, "minecraft:iron_helmet", 1),
            stack_of(server, "minecraft:shield", 1),
        );
        let mut inventory = server.world_mut().get_mut::<PlayerInventory>(client.entity).unwrap();
        inventory.main_mut().set(4, bread.clone());
        inventory.main_mut().set(30, bread);
        inventory.armor_mut().set(0, helmet);
        inventory.offhand_mut().set(0, shield);
    }

    fn dropped_items(server: &mut TestServer) -> usize {
        server.world_mut().query::<&crate::item::item_entity::ItemEntity>().iter(server.world()).count()
    }

    #[test]
    fn dying_drops_the_whole_inventory_at_the_death_position() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        fill_inventory(&mut server, &alice);
        alice.drain(&mut server);

        kill(&mut server, &alice);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert!(inventory.main().slots().iter().all(ItemStack::is_empty));
        assert!(inventory.armor().slots().iter().all(ItemStack::is_empty));
        assert!(inventory.offhand().slots().iter().all(ItemStack::is_empty));
        assert_eq!(dropped_items(&mut server), 4);
        assert!(alice.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::InventoryContentPacket(_))));
    }

    fn added_actors(packets: &[BedrockProtocol]) -> Vec<<BedrockProtocol as ProtoVersionPackets>::AddActorPacket> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::AddActorPacket(packet) => Some((**packet).clone()),
                _ => None,
            })
            .collect()
    }

    fn metadata_float(packet: &<BedrockProtocol as ProtoVersionPackets>::AddActorPacket, id: fn(&bedrock::protocol::v924::enums::ActorDataIDs) -> bool) -> Option<f32> {
        packet.actor_data.iter().find_map(|item| match (&item.data_item_type, id(&item.data_item_id)) {
            (bedrock::protocol::v2168::enums::DataItemType::Float(value), true) => Some(*value),
            _ => None,
        })
    }

    #[test]
    fn summon_spawns_a_pig_and_shows_it_with_its_size_and_attributes() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        server.world_mut().get_mut::<crate::player::chunk_view::ChunkView>(alice.entity).unwrap().radius = 4;
        run_command(&mut server, &alice, "summon pig 5 4 -6.5");
        server.tick(2);

        let added = added_actors(&alice.drain(&mut server));
        assert_eq!(added.len(), 1);
        let pig = &added[0];
        assert_eq!(pig.actor_type, "minecraft:pig");
        assert!((pig.position.0 - 5.0).abs() < 1e-4 && (pig.position.2 + 6.5).abs() < 1e-4, "{:?}", pig.position);
        assert_eq!(metadata_float(pig, |id| matches!(id, ActorDataIDs::Reserved053)), Some(0.9));
        assert_eq!(metadata_float(pig, |id| matches!(id, ActorDataIDs::Reserved054)), Some(0.9));
        assert_eq!(metadata_float(pig, |id| matches!(id, ActorDataIDs::Reserved038)), Some(1.0));
        assert!(pig.attributes.iter().any(|attribute| attribute.attribute_name == "minecraft:health" && attribute.max_value == 10.0));
        let actor = server
            .world_mut()
            .query::<(&ActorId, &crate::actor::storage::ActorIdentifier)>()
            .iter(server.world())
            .next()
            .map(|(actor, identifier)| (actor.runtime_id, identifier.0));
        assert_eq!(actor.map(|(_, identifier)| identifier), Some("minecraft:pig"));
        assert_eq!(pig.target_runtime_id.0, actor.unwrap().0);
    }

    #[test]
    fn summon_defaults_to_the_sender_position_and_the_pig_falls_to_the_ground() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().position = Vec3::new(8.5, 30.0 + crate::player::PLAYER_EYE_HEIGHT, 8.5);

        run_command(&mut server, &alice, "summon minecraft:armor_stand");
        server.tick(80);

        let mut query = server.world_mut().query::<(&Transform, &crate::actor::storage::ActorIdentifier)>();
        let (transform, identifier) = query.iter(server.world()).next().expect("armor stand exists");
        assert_eq!(identifier.0, "minecraft:armor_stand");
        assert!((transform.position.x - 8.5).abs() < 1e-3 && (transform.position.z - 8.5).abs() < 1e-3);
        assert!(transform.position.y < 30.0 && transform.position.y >= GROUND_TOP as f32 - 1e-3, "fell to {}", transform.position.y);
    }

    #[test]
    fn summon_rejects_unknown_and_hidden_kinds() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "summon nothing");
        run_command(&mut server, &alice, "summon item");
        server.tick(2);

        assert!(server.world_mut().query::<&crate::actor::storage::ActorIdentifier>().iter(server.world()).next().is_none());
    }

    #[test]
    fn dropped_items_are_still_shown_to_nearby_players() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        fill_inventory(&mut server, &alice);
        server.world_mut().get_mut::<crate::player::chunk_view::ChunkView>(alice.entity).unwrap().radius = 4;
        server.tick(2);
        alice.drain(&mut server);

        kill(&mut server, &alice);
        server.tick(2);

        let shown = alice.drain(&mut server).iter().filter(|packet| matches!(packet, BedrockProtocol::AddItemActorPacket(_))).count();
        assert_eq!(shown, 4);
    }

    #[test]
    fn keep_inventory_and_creative_players_keep_their_items_when_dying() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        fill_inventory(&mut server, &alice);
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().rules.keep_inventory = true;
        kill(&mut server, &alice);
        assert_eq!(dropped_items(&mut server), 0);
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(4).unwrap().count, 3);

        let bob = server.connect("Bob");
        fill_inventory(&mut server, &bob);
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().rules.keep_inventory = false;
        *server.world_mut().get_mut::<Gamemode>(bob.entity).unwrap() = Gamemode::Creative;
        kill(&mut server, &bob);
        assert_eq!(dropped_items(&mut server), 0);
        assert_eq!(server.world().get::<PlayerInventory>(bob.entity).unwrap().main().get(4).unwrap().count, 3);
    }

    fn give_stack(server: &mut TestServer, client: &FakeClient, slot: usize, stack: ItemStack) {
        server.world_mut().get_mut::<PlayerInventory>(client.entity).unwrap().main_mut().set(slot, stack);
    }

    const CHEST_POSITION: IVec3 = IVec3::new(2, GROUND_TOP + 1, 0);

    fn place_container(server: &mut TestServer, identifier: &str, position: IVec3, pair: Option<ChestPair>, contents: &[(usize, ItemStack)]) {
        let block = server.block_id(identifier);
        let kind = container_kind(server.world().resource::<BlockRegistry>(), block).unwrap();
        let mut inventory = Inventory::new(if pair.is_some() { DOUBLE_CHEST_SIZE } else { CHEST_SIZE });
        for (slot, stack) in contents {
            inventory.set(*slot, stack.clone());
        }
        let nbt = container_to_nbt(kind, position, pair, &inventory, server.world().resource::<ItemRegistry>(), server.world().resource::<BlockRegistry>());
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        assert!(dimension.set_block(position.x, position.y, position.z, 0, block));
        assert!(dimension.set_block_entity(position.x, position.y, position.z, nbt));
    }

    fn place_chest(server: &mut TestServer, contents: &[(usize, ItemStack)]) {
        place_container(server, "minecraft:chest", CHEST_POSITION, None, contents);
    }

    fn saved_container(server: &TestServer, position: IVec3, size: usize) -> Option<Inventory> {
        let nbt = server.level().dimension(0).unwrap().get_block_entity(position.x, position.y, position.z)?;
        Some(container_from_nbt(nbt, size, server.world().resource::<ItemRegistry>(), server.level()))
    }

    fn saved_chest(server: &TestServer) -> Option<Inventory> {
        saved_container(server, CHEST_POSITION, CHEST_SIZE)
    }

    fn open_at(server: &mut TestServer, client: &FakeClient, position: IVec3) {
        use_item_on(server, client, position, FACE_UP, None);
        server.tick(1);
    }

    fn use_item_on(server: &mut TestServer, client: &FakeClient, position: IVec3, face: i32, slot: Option<u8>) {
        server
            .world_mut()
            .resource_mut::<bevy_ecs::message::Messages<crate::world::block::BlockActionMessage>>()
            .write(crate::world::block::BlockActionMessage {
                entity: client.entity,
                action: PlayerActionType::StartItemUseOn,
                position,
                face,
                slot,
            });
    }

    fn open_chest(server: &mut TestServer, client: &FakeClient) {
        open_at(server, client, CHEST_POSITION);
    }

    fn is_viewing(server: &TestServer, client: &FakeClient) -> bool {
        server.world().get::<OpenContainer>(client.entity).is_some()
    }

    fn chest_stack_id(server: &TestServer, slot: usize) -> i32 {
        server
            .world()
            .resource::<ContainerStore>()
            .get(&ContainerKey::Block(0, CHEST_POSITION))
            .expect("chest is open")
            .stack_id(slot)
    }

    fn slot_info(container: ContainerEnumName, slot: i8, raw_id: i32) -> ItemStackRequestSlotInfo<BedrockProtocol> {
        ItemStackRequestSlotInfo {
            container_name: FullContainerName { container, dynamic_id: None },
            slot,
            raw_id,
        }
    }

    fn take_request(amount: i8, source: ItemStackRequestSlotInfo<BedrockProtocol>, destination: ItemStackRequestSlotInfo<BedrockProtocol>) -> BedrockProtocol {
        BedrockProtocol::ItemStackRequestPacket(
            ItemStackRequestPacket {
                requests: vec![RequestsEntry {
                    client_request_id: 7,
                    actions: vec![ItemStackRequestActionType::Take { amount, source, destination }],
                    strings_to_filter: Vec::new(),
                    strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
                }],
            }
            .into(),
        )
    }

    fn close_packet() -> BedrockProtocol {
        BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id: CONTAINER_WINDOW,
                container_type: ContainerType::Container,
                server_initiated_close: false,
            }
            .into(),
        )
    }

    fn chest_content(packets: &[BedrockProtocol]) -> Option<Vec<(i16, u16)>> {
        packets.iter().find_map(|packet| match packet {
            BedrockProtocol::InventoryContentPacket(content) if content.inventory_id == CONTAINER_WINDOW.0 as u32 => Some(content.slots.iter().map(|slot| (slot.id, slot.stack_size)).collect()),
            _ => None,
        })
    }

    fn lid_events(packets: &[BedrockProtocol]) -> Vec<i32> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::BlockEventPacket(event) => Some(event.event_value),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn right_clicking_a_chest_opens_it_with_its_saved_contents() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 5);
        place_chest(&mut server, &[(0, apples.clone())]);
        alice.drain(&mut server);

        open_chest(&mut server, &alice);

        let packets = alice.drain(&mut server);
        let opened = packets.iter().any(|packet| {
            matches!(packet, BedrockProtocol::ContainerOpenPacket(open)
                if open.container_id == CONTAINER_WINDOW && (open.position.x, open.position.y, open.position.z) == (CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z))
        });
        assert!(opened, "{packets:?}");
        let content = chest_content(&packets).expect("the chest content is sent");
        assert_eq!(content.len(), CHEST_SIZE);
        assert_eq!(content[0], (apples.id, 5));
        assert_eq!(content[1], (0, 0));
        assert_eq!(lid_events(&packets), vec![1]);
        assert!(is_viewing(&server, &alice));
    }

    #[test]
    fn a_sneaking_player_holding_an_item_places_instead_of_opening() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_chest(&mut server, &[]);
        let stone = server.block_id("minecraft:stone");
        let runtime = runtime_id(&server, &alice);
        give(&mut server, &alice, 0, stone);
        alice.send(&mut server, equip_packet(runtime, 0, stone));
        server.world_mut().entity_mut(alice.entity).insert(PlayerFlags { sneaking: true, ..Default::default() });

        open_chest(&mut server, &alice);

        assert!(!is_viewing(&server, &alice));
        let above = CHEST_POSITION + IVec3::Y;
        assert_eq!(server.level().get_block(0, above.x, above.y, above.z, 0), Some(stone));

        server.world_mut().entity_mut(alice.entity).insert(PlayerFlags::default());
        open_chest(&mut server, &alice);

        assert!(is_viewing(&server, &alice));
    }

    #[test]
    fn moving_items_out_of_a_chest_updates_the_inventory_and_the_saved_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 12);
        place_chest(&mut server, &[(0, apples.clone())]);
        open_chest(&mut server, &alice);
        alice.drain(&mut server);

        let source = slot_info(ContainerEnumName::LevelEntityContainer, 0, chest_stack_id(&server, 0));
        let destination = slot_info(ContainerEnumName::HotbarContainer, 2, 0);
        alice.send(&mut server, take_request(5, source, destination));
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.main().get(2), Some(&ItemStack { count: 5, ..apples.clone() }));
        assert_eq!(saved_chest(&server).unwrap().get(0), Some(&ItemStack { count: 7, ..apples }));
        let responded = alice.drain(&mut server).iter().any(|packet| match packet {
            BedrockProtocol::ItemStackResponsePacket(response) => response.responses.iter().any(|info| matches!(info.result, ItemStackNetResult::Success)),
            _ => false,
        });
        assert!(responded);
    }

    #[test]
    fn a_stale_chest_stack_id_is_rejected_and_the_chest_is_resent() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 12);
        place_chest(&mut server, &[(0, apples.clone())]);
        open_chest(&mut server, &alice);
        alice.drain(&mut server);

        let source = slot_info(ContainerEnumName::LevelEntityContainer, 0, chest_stack_id(&server, 0) + 1000);
        alice.send(&mut server, take_request(5, source, slot_info(ContainerEnumName::HotbarContainer, 2, 0)));
        server.tick(1);

        let packets = alice.drain(&mut server);
        assert_eq!(chest_content(&packets).expect("the chest is resent")[0], (apples.id, 12));
        assert!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(2).unwrap().is_empty());
    }

    #[test]
    fn chest_slots_are_refused_without_an_open_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 12);
        give_stack(&mut server, &alice, 0, apples.clone());
        alice.drain(&mut server);

        let source = slot_info(ContainerEnumName::HotbarContainer, 0, server.world().get::<PlayerInventory>(alice.entity).unwrap().main().stack_id(0));
        alice.send(&mut server, take_request(1, source, slot_info(ContainerEnumName::LevelEntityContainer, 0, 0)));
        server.tick(1);

        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(0), Some(&apples));
    }

    #[test]
    fn every_viewer_sees_a_chest_change() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        let apples = stack_of(&server, "minecraft:apple", 12);
        place_chest(&mut server, &[(0, apples)]);
        open_chest(&mut server, &alice);
        open_chest(&mut server, &bob);
        alice.drain(&mut server);
        bob.drain(&mut server);

        let source = slot_info(ContainerEnumName::LevelEntityContainer, 0, chest_stack_id(&server, 0));
        alice.send(&mut server, take_request(12, source, slot_info(ContainerEnumName::HotbarContainer, 0, 0)));
        server.tick(1);

        assert_eq!(chest_content(&bob.drain(&mut server)).expect("bob is updated")[0], (0, 0));
        assert!(chest_content(&alice.drain(&mut server)).is_none(), "the actor gets request responses instead");
    }

    #[test]
    fn closing_the_window_releases_the_chest_and_closes_the_lid_for_the_last_viewer() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        place_chest(&mut server, &[]);
        open_chest(&mut server, &alice);
        open_chest(&mut server, &bob);
        alice.drain(&mut server);
        bob.drain(&mut server);

        alice.send(&mut server, close_packet());
        server.tick(2);

        assert!(!is_viewing(&server, &alice));
        assert!(is_viewing(&server, &bob));
        assert!(lid_events(&bob.drain(&mut server)).is_empty());

        bob.send(&mut server, close_packet());
        server.tick(2);

        assert!(!is_viewing(&server, &bob));
        assert!(server.world().resource::<ContainerStore>().get(&ContainerKey::Block(0, CHEST_POSITION)).is_none());
        assert_eq!(lid_events(&alice.drain(&mut server)), vec![0]);
    }

    #[test]
    fn walking_away_closes_the_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_chest(&mut server, &[]);
        open_chest(&mut server, &alice);
        alice.drain(&mut server);

        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().position = Vec3::new(40.0, GROUND_TOP as f32 + 2.0, 40.0);
        server.tick(1);

        let closed = alice
            .drain(&mut server)
            .iter()
            .any(|packet| matches!(packet, BedrockProtocol::ContainerClosePacket(close) if close.server_initiated_close && close.container_id == CONTAINER_WINDOW));
        assert!(closed);
        assert!(!is_viewing(&server, &alice));
    }

    #[test]
    fn breaking_a_chest_drops_its_contents_and_closes_it_for_viewers() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let contents = [(0, stack_of(&server, "minecraft:apple", 5)), (13, stack_of(&server, "minecraft:bread", 3))];
        place_chest(&mut server, &contents);
        open_chest(&mut server, &bob);
        bob.drain(&mut server);
        let runtime = runtime_id(&server, &alice);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, CHEST_POSITION, FACE_UP));
        server.tick(2);

        assert_eq!(dropped_items(&mut server), 2);
        assert!(saved_chest(&server).is_none());
        assert!(!is_viewing(&server, &bob));
        assert!(bob.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::ContainerClosePacket(_))));
    }

    #[test]
    fn a_chest_keeps_its_items_across_being_closed_and_reopened() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 12);
        place_chest(&mut server, &[(0, apples.clone())]);
        open_chest(&mut server, &alice);
        let source = slot_info(ContainerEnumName::LevelEntityContainer, 0, chest_stack_id(&server, 0));
        alice.send(&mut server, take_request(4, source, slot_info(ContainerEnumName::HotbarContainer, 1, 0)));
        alice.send(&mut server, close_packet());
        server.tick(2);
        alice.drain(&mut server);

        open_chest(&mut server, &alice);

        let content = chest_content(&alice.drain(&mut server)).expect("the chest content is sent");
        assert_eq!(content[0], (apples.id, 8));
    }

    const SECOND_CHEST_POSITION: IVec3 = IVec3::new(3, GROUND_TOP + 1, 0);

    fn face_player(server: &mut TestServer, client: &FakeClient, pitch: f32, yaw: f32) {
        server.world_mut().get_mut::<Transform>(client.entity).unwrap().rotation = glam::Vec2::new(pitch, yaw);
    }

    fn place_by_hand(server: &mut TestServer, client: &FakeClient, identifier: &str, position: IVec3) {
        let block = server.block_id(identifier);
        give(server, client, 0, block);
        let runtime = runtime_id(server, client);
        client.send(server, equip_packet(runtime, 0, block));
        use_item_on(server, client, position - IVec3::Y, FACE_UP, Some(0));
        server.tick(1);
    }

    fn pair_at(server: &TestServer, position: IVec3) -> Option<ChestPair> {
        server.level().dimension(0).unwrap().get_block_entity(position.x, position.y, position.z).and_then(chest_pair)
    }

    fn chest_with_facing(server: &TestServer, identifier: &str, facing: &str) -> i32 {
        server
            .world()
            .resource::<BlockRegistry>()
            .get_block_id_with_states(
                identifier,
                &[("minecraft:cardinal_direction", crate::block::state::block_state::BlockState::Enum(facing.to_string().into()))],
            )
            .expect("block with facing")
    }

    fn block_at(server: &TestServer, position: IVec3) -> Option<i32> {
        server.level().get_block(0, position.x, position.y, position.z, 0)
    }

    fn actor_data_updates(packets: &[BedrockProtocol]) -> usize {
        packets.iter().filter(|packet| matches!(packet, BedrockProtocol::BlockActorDataPacket(_))).count()
    }

    fn place_double_chest(server: &mut TestServer, lead_contents: &[(usize, ItemStack)]) {
        let lead = ChestPair {
            lead: true,
            partner: SECOND_CHEST_POSITION,
        };
        let follower = ChestPair { lead: false, partner: CHEST_POSITION };
        place_container(server, "minecraft:chest", CHEST_POSITION, Some(lead), lead_contents);
        place_container(server, "minecraft:chest", SECOND_CHEST_POSITION, Some(follower), &[]);
    }

    #[test]
    fn placed_chests_face_the_player_and_adjacent_ones_with_the_same_facing_pair_up() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        face_player(&mut server, &alice, 0.0, 0.0);

        place_by_hand(&mut server, &alice, "minecraft:chest", CHEST_POSITION);
        assert_eq!(block_at(&server, CHEST_POSITION), Some(chest_with_facing(&server, "minecraft:chest", "north")));
        assert_eq!(pair_at(&server, CHEST_POSITION), None);
        alice.drain(&mut server);

        place_by_hand(&mut server, &alice, "minecraft:chest", SECOND_CHEST_POSITION);

        assert_eq!(block_at(&server, SECOND_CHEST_POSITION), Some(chest_with_facing(&server, "minecraft:chest", "north")));
        assert_eq!(
            pair_at(&server, CHEST_POSITION),
            Some(ChestPair {
                lead: true,
                partner: SECOND_CHEST_POSITION
            })
        );
        assert_eq!(pair_at(&server, SECOND_CHEST_POSITION), Some(ChestPair { lead: false, partner: CHEST_POSITION }));
        assert_eq!(actor_data_updates(&alice.drain(&mut server)), 2);
    }

    #[test]
    fn chests_facing_different_ways_or_of_different_kinds_stay_single() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        face_player(&mut server, &alice, 0.0, 0.0);
        place_by_hand(&mut server, &alice, "minecraft:chest", CHEST_POSITION);

        face_player(&mut server, &alice, 0.0, 180.0);
        place_by_hand(&mut server, &alice, "minecraft:chest", SECOND_CHEST_POSITION);
        assert_eq!(block_at(&server, SECOND_CHEST_POSITION), Some(chest_with_facing(&server, "minecraft:chest", "south")));
        assert_eq!(pair_at(&server, CHEST_POSITION), None);
        assert_eq!(pair_at(&server, SECOND_CHEST_POSITION), None);

        let third = SECOND_CHEST_POSITION + IVec3::X;
        place_by_hand(&mut server, &alice, "minecraft:trapped_chest", third);
        assert_eq!(pair_at(&server, third), None);
        assert_eq!(pair_at(&server, SECOND_CHEST_POSITION), None);
    }

    #[test]
    fn a_chest_that_already_holds_items_keeps_them_when_it_is_paired() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        face_player(&mut server, &alice, 0.0, 0.0);
        let apples = stack_of(&server, "minecraft:apple", 6);
        place_chest(&mut server, &[(2, apples.clone())]);
        let facing = chest_with_facing(&server, "minecraft:chest", "north");
        let nbt = server
            .level()
            .dimension(0)
            .unwrap()
            .get_block_entity(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z)
            .unwrap()
            .clone();
        let dimension = server.world_mut().resource_mut::<Level>().dimension_mut(0).unwrap().id();
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(dimension).unwrap();
        dimension.set_block(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z, 0, facing);
        dimension.set_block_entity(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z, nbt);

        place_by_hand(&mut server, &alice, "minecraft:chest", SECOND_CHEST_POSITION);
        alice.drain(&mut server);
        open_at(&mut server, &alice, SECOND_CHEST_POSITION);

        let content = chest_content(&alice.drain(&mut server)).expect("the double chest content is sent");
        assert_eq!(content.len(), DOUBLE_CHEST_SIZE);
        assert_eq!(content[2], (apples.id, 6));
    }

    #[test]
    fn opening_either_half_of_a_double_chest_shows_all_54_slots_and_lifts_both_lids() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 5);
        let bread = stack_of(&server, "minecraft:bread", 3);
        place_double_chest(&mut server, &[(0, apples.clone()), (30, bread.clone())]);
        alice.drain(&mut server);

        open_at(&mut server, &alice, SECOND_CHEST_POSITION);

        let packets = alice.drain(&mut server);
        let opened_at = packets.iter().find_map(|packet| match packet {
            BedrockProtocol::ContainerOpenPacket(open) => Some((open.position.x, open.position.y, open.position.z)),
            _ => None,
        });
        assert_eq!(opened_at, Some((CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z)));
        let content = chest_content(&packets).expect("the content is sent");
        assert_eq!(content.len(), DOUBLE_CHEST_SIZE);
        assert_eq!(content[0], (apples.id, 5));
        assert_eq!(content[30], (bread.id, 3));
        assert_eq!(lid_events(&packets), vec![1, 1]);
        assert_eq!(server.world().get::<OpenContainer>(alice.entity).unwrap().key(), ContainerKey::Block(0, CHEST_POSITION));
    }

    #[test]
    fn items_moved_in_a_double_chest_are_saved_in_the_lead_half() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bread = stack_of(&server, "minecraft:bread", 3);
        place_double_chest(&mut server, &[(30, bread.clone())]);
        open_at(&mut server, &alice, CHEST_POSITION);
        alice.drain(&mut server);

        let source = slot_info(ContainerEnumName::LevelEntityContainer, 30, chest_stack_id(&server, 30));
        alice.send(&mut server, take_request(2, source, slot_info(ContainerEnumName::HotbarContainer, 0, 0)));
        server.tick(1);

        assert_eq!(
            server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(0),
            Some(&ItemStack { count: 2, ..bread.clone() })
        );
        let saved = saved_container(&server, CHEST_POSITION, DOUBLE_CHEST_SIZE).unwrap();
        assert_eq!(saved.get(30), Some(&ItemStack { count: 1, ..bread }));
        assert!(pair_at(&server, CHEST_POSITION).is_some_and(|pair| pair.lead));
    }

    #[test]
    fn breaking_the_follower_half_drops_its_half_and_leaves_a_single_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let apples = stack_of(&server, "minecraft:apple", 5);
        let bread = stack_of(&server, "minecraft:bread", 3);
        place_double_chest(&mut server, &[(0, apples.clone()), (30, bread)]);
        open_at(&mut server, &bob, CHEST_POSITION);
        bob.drain(&mut server);
        let runtime = runtime_id(&server, &alice);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, SECOND_CHEST_POSITION, FACE_UP));
        server.tick(2);

        assert_eq!(dropped_items(&mut server), 1);
        assert_eq!(pair_at(&server, CHEST_POSITION), None);
        assert!(
            server
                .level()
                .dimension(0)
                .unwrap()
                .get_block_entity(SECOND_CHEST_POSITION.x, SECOND_CHEST_POSITION.y, SECOND_CHEST_POSITION.z)
                .is_none()
        );
        assert_eq!(saved_chest(&server).unwrap().get(0), Some(&apples));
        assert!(!is_viewing(&server, &bob));
        assert!(actor_data_updates(&bob.drain(&mut server)) >= 1);
    }

    #[test]
    fn breaking_the_lead_half_hands_the_other_half_to_the_survivor() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let bread = stack_of(&server, "minecraft:bread", 3);
        let apples = stack_of(&server, "minecraft:apple", 5);
        place_double_chest(&mut server, &[(0, apples), (30, bread.clone())]);
        let runtime = runtime_id(&server, &alice);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, CHEST_POSITION, FACE_UP));
        server.tick(2);

        assert_eq!(dropped_items(&mut server), 1);
        assert_eq!(pair_at(&server, SECOND_CHEST_POSITION), None);
        let survivor = saved_container(&server, SECOND_CHEST_POSITION, CHEST_SIZE).unwrap();
        assert_eq!(survivor.get(3), Some(&bread));
        alice.drain(&mut server);
        open_at(&mut server, &alice, SECOND_CHEST_POSITION);
        assert_eq!(chest_content(&alice.drain(&mut server)).expect("the single chest content is sent").len(), CHEST_SIZE);
    }

    #[test]
    fn pairing_a_chest_somebody_has_open_closes_it_for_them() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        face_player(&mut server, &alice, 0.0, 0.0);
        place_by_hand(&mut server, &alice, "minecraft:chest", CHEST_POSITION);
        open_at(&mut server, &bob, CHEST_POSITION);
        assert!(is_viewing(&server, &bob));

        place_by_hand(&mut server, &alice, "minecraft:chest", SECOND_CHEST_POSITION);
        server.tick(2);

        assert!(!is_viewing(&server, &bob));
    }

    #[test]
    fn a_trapped_chest_opens_like_a_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 5);
        place_container(&mut server, "minecraft:trapped_chest", CHEST_POSITION, None, &[(0, apples.clone())]);
        alice.drain(&mut server);

        open_chest(&mut server, &alice);

        let packets = alice.drain(&mut server);
        assert_eq!(chest_content(&packets).expect("content is sent")[0], (apples.id, 5));
        assert_eq!(lid_events(&packets), vec![1]);
    }

    fn barrel_open_bit(server: &TestServer, position: IVec3) -> Option<bool> {
        let block = block_at(server, position)?;
        match server.world().resource::<BlockRegistry>().get_permutation(block)?.get_state_value("open_bit")? {
            crate::block::state::block_state::BlockState::Bool(open) => Some(*open),
            _ => None,
        }
    }

    fn barrel_facing_direction(server: &TestServer, position: IVec3) -> Option<i32> {
        let block = block_at(server, position)?;
        match server.world().resource::<BlockRegistry>().get_permutation(block)?.get_state_value("facing_direction")? {
            crate::block::state::block_state::BlockState::Int(facing) => Some(*facing),
            _ => None,
        }
    }

    #[test]
    fn a_barrel_faces_the_player_opens_with_its_state_bit_and_keeps_its_items() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        face_player(&mut server, &alice, 80.0, 0.0);
        place_by_hand(&mut server, &alice, "minecraft:barrel", CHEST_POSITION);
        assert_eq!(barrel_facing_direction(&server, CHEST_POSITION), Some(1));
        assert_eq!(barrel_open_bit(&server, CHEST_POSITION), Some(false));
        alice.drain(&mut server);

        open_at(&mut server, &alice, CHEST_POSITION);
        let packets = alice.drain(&mut server);
        assert_eq!(chest_content(&packets).expect("content is sent").len(), CHEST_SIZE);
        assert!(lid_events(&packets).is_empty());
        assert_eq!(barrel_open_bit(&server, CHEST_POSITION), Some(true));
        assert_eq!(barrel_facing_direction(&server, CHEST_POSITION), Some(1));

        let apples = stack_of(&server, "minecraft:apple", 4);
        give_stack(&mut server, &alice, 5, apples.clone());
        let source = slot_info(ContainerEnumName::HotbarContainer, 5, server.world().get::<PlayerInventory>(alice.entity).unwrap().main().stack_id(5));
        alice.send(&mut server, take_request(4, source, slot_info(ContainerEnumName::LevelEntityContainer, 7, 0)));
        alice.send(&mut server, close_packet());
        server.tick(2);

        assert_eq!(barrel_open_bit(&server, CHEST_POSITION), Some(false));
        let nbt = server.level().dimension(0).unwrap().get_block_entity(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z).unwrap();
        let nbtx::Value::Compound(tag) = nbt else { panic!("compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Barrel".into())));
        assert_eq!(saved_container(&server, CHEST_POSITION, CHEST_SIZE).unwrap().get(7), Some(&apples));
    }

    #[test]
    fn horizontal_barrels_face_back_at_the_player() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        face_player(&mut server, &alice, 0.0, 180.0);
        place_by_hand(&mut server, &alice, "minecraft:barrel", CHEST_POSITION);
        assert_eq!(barrel_facing_direction(&server, CHEST_POSITION), Some(3));
    }

    fn place_ender_chest(server: &mut TestServer) {
        let ender = server.block_id("minecraft:ender_chest");
        let mut level = server.world_mut().resource_mut::<Level>();
        assert!(level.dimension_mut(0).unwrap().set_block(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z, 0, ender));
    }

    #[test]
    fn an_ender_chest_shows_the_players_own_inventory_and_saves_changes_to_it() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        let apples = stack_of(&server, "minecraft:apple", 5);
        let bread = stack_of(&server, "minecraft:bread", 1);
        place_ender_chest(&mut server);
        server.world_mut().get_mut::<crate::player::inventory::EnderChest>(alice.entity).unwrap().0.set(1, apples.clone());
        give_stack(&mut server, &alice, 0, bread.clone());
        alice.drain(&mut server);
        bob.drain(&mut server);

        open_chest(&mut server, &alice);
        let alice_packets = alice.drain(&mut server);
        open_chest(&mut server, &bob);
        let content = chest_content(&alice_packets).expect("content is sent");
        assert_eq!(content.len(), CHEST_SIZE);
        assert_eq!(content[1], (apples.id, 5));
        assert_eq!(lid_events(&alice_packets), vec![1]);
        assert!(chest_content(&bob.drain(&mut server)).expect("bob gets his own content").iter().all(|slot| *slot == (0, 0)));

        let hotbar_id = server.world().get::<PlayerInventory>(alice.entity).unwrap().main().stack_id(0);
        alice.send(
            &mut server,
            take_request(1, slot_info(ContainerEnumName::HotbarContainer, 0, hotbar_id), slot_info(ContainerEnumName::LevelEntityContainer, 3, 0)),
        );
        server.tick(1);

        let ender = server.world().get::<crate::player::inventory::EnderChest>(alice.entity).unwrap();
        assert_eq!(ender.0.get(3), Some(&bread));
        assert!(server.world().get::<crate::player::inventory::EnderChest>(bob.entity).unwrap().0.get(3).unwrap().is_empty());
        assert!(chest_content(&bob.drain(&mut server)).is_none(), "the other player's chest is unaffected");
    }

    #[test]
    fn closing_the_last_ender_chest_viewer_closes_the_lid_and_releases_the_inventory() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_ender_chest(&mut server);
        open_chest(&mut server, &alice);
        alice.drain(&mut server);

        alice.send(&mut server, close_packet());
        server.tick(2);

        assert!(!is_viewing(&server, &alice));
        assert!(server.world().resource::<ContainerStore>().get(&ContainerKey::Ender(alice.entity)).is_none());
        assert_eq!(lid_events(&alice.drain(&mut server)), vec![0]);
    }

    #[test]
    fn dying_closes_the_open_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_chest(&mut server, &[]);
        open_chest(&mut server, &alice);
        assert!(is_viewing(&server, &alice));

        kill(&mut server, &alice);

        assert!(!is_viewing(&server, &alice));
    }

    #[test]
    fn leaving_with_a_barrel_open_closes_it() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_container(&mut server, "minecraft:barrel", CHEST_POSITION, None, &[]);
        open_at(&mut server, &alice, CHEST_POSITION);
        assert_eq!(barrel_open_bit(&server, CHEST_POSITION), Some(true));

        alice.disconnect(&mut server);
        server.tick(1);

        assert_eq!(barrel_open_bit(&server, CHEST_POSITION), Some(false));
    }

    #[test]
    fn broken_blocks_drop_the_plain_unlit_item() {
        let server = TestServer::new();
        let blocks = server.world().resource::<BlockRegistry>();
        let items = server.world().resource::<ItemRegistry>();
        let lit = blocks.get_block_id("minecraft:lit_furnace").unwrap();
        let furnace = blocks.get_block_id("minecraft:furnace").unwrap();

        let dropped = crate::network::handler::inventory::picked_item(blocks, items, lit).unwrap();

        assert_eq!(dropped.id, items.get("minecraft:furnace").unwrap());
        assert_eq!(dropped.block_runtime_id, furnace);
        let open_barrel = blocks
            .get_block_id_with_states(
                "minecraft:barrel",
                &[
                    ("facing_direction", crate::block::state::block_state::BlockState::Int(3)),
                    ("open_bit", crate::block::state::block_state::BlockState::Bool(true)),
                ],
            )
            .unwrap();
        let barrel = crate::network::handler::inventory::picked_item(blocks, items, open_barrel).unwrap();
        assert_eq!(barrel.block_runtime_id, blocks.get_block_id("minecraft:barrel").unwrap());
    }

    fn flag_bits(items: &[bedrock::protocol::v662::types::DataItem<BedrockProtocol>]) -> Option<i64> {
        items.iter().find_map(|item| match (&item.data_item_id, &item.data_item_type) {
            (ActorDataIDs::Reserved0, DataItemType::Int64(bits)) => Some(*bits),
            _ => None,
        })
    }

    fn flags_of(packets: &[BedrockProtocol], runtime: u64) -> Vec<i64> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::SetActorDataPacket(data) if data.target_runtime_id.0 == runtime => flag_bits(&data.actor_data),
                _ => None,
            })
            .collect()
    }

    fn equipment_of(packets: &[BedrockProtocol], runtime: u64) -> Vec<(i16, i8)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::MobEquipmentPacket(equipment) if equipment.target_runtime_id.0 == runtime => Some((equipment.item.id, equipment.selected_slot)),
                _ => None,
            })
            .collect()
    }

    fn armor_of(packets: &[BedrockProtocol], runtime: u64) -> Vec<i16> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::MobArmorEquipmentPacket(armor) if armor.target_runtime_id.0 == runtime => Some(armor.head.id),
                _ => None,
            })
            .collect()
    }

    fn swings_of(packets: &[BedrockProtocol], runtime: u64) -> usize {
        packets
            .iter()
            .filter(|packet| matches!(packet, BedrockProtocol::AnimatePacket(animate) if animate.target_runtime_id.0 == runtime && matches!(animate.action, AnimatePacketAction::Swing)))
            .count()
    }

    fn swing_packet(runtime: u64) -> BedrockProtocol {
        BedrockProtocol::AnimatePacket(
            AnimatePacket {
                action: AnimatePacketAction::Swing,
                target_runtime_id: ActorRuntimeID(runtime),
                data: 0.0,
                swing_source: None,
                hand: 0,
            }
            .into(),
        )
    }

    fn watch(server: &mut TestServer, client: &FakeClient) {
        server.world_mut().get_mut::<ChunkView>(client.entity).unwrap().radius = 2;
    }

    fn two_watching_players(server: &mut TestServer) -> (FakeClient, FakeClient) {
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        watch(server, &alice);
        watch(server, &bob);
        server.tick(3);
        alice.drain(server);
        bob.drain(server);
        (alice, bob)
    }

    fn sneak_bit() -> i64 {
        1 << ActorFlags::Sneaking as u32
    }

    fn helmet() -> ItemStack {
        ItemStack {
            id: 7,
            count: 1,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        }
    }

    fn start(server: &mut TestServer, client: &FakeClient, action: PlayerActionType) {
        let runtime = runtime_id(server, client);
        client.send(server, action_packet(runtime, action, IVec3::ZERO, 0));
    }

    #[test]
    fn a_sneaking_player_is_seen_sneaking_by_viewers_only_when_it_changes() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);

        start(&mut server, &alice, PlayerActionType::StartSneaking);
        server.tick(1);
        let seen = flags_of(&bob.drain(&mut server), runtime);
        assert_eq!(seen.len(), 1);
        assert_ne!(seen[0] & sneak_bit(), 0);
        assert!(flags_of(&alice.drain(&mut server), runtime).is_empty());

        start(&mut server, &alice, PlayerActionType::StartSneaking);
        server.tick(1);
        assert!(flags_of(&bob.drain(&mut server), runtime).is_empty());

        start(&mut server, &alice, PlayerActionType::StopSneaking);
        server.tick(1);
        let seen = flags_of(&bob.drain(&mut server), runtime);
        assert_eq!(seen.iter().map(|bits| bits & sneak_bit()).collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn sprinting_swimming_gliding_and_crawling_reach_viewers() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);

        for (action, flag) in [
            (PlayerActionType::StartSprinting, ActorFlags::Sprinting),
            (PlayerActionType::StartSwimming, ActorFlags::Swimming),
            (PlayerActionType::StartGliding, ActorFlags::Gliding),
        ] {
            start(&mut server, &alice, action);
            server.tick(1);
            let seen = flags_of(&bob.drain(&mut server), runtime);
            assert_ne!(seen.last().copied().unwrap_or(0) & (1 << flag as u32), 0);
        }

        start(&mut server, &alice, PlayerActionType::StartCrawling);
        server.tick(1);
        let extended = bob.drain(&mut server).into_iter().find_map(|packet| match packet {
            BedrockProtocol::SetActorDataPacket(data) => data.actor_data.iter().find_map(|item| match (&item.data_item_id, &item.data_item_type) {
                (ActorDataIDs::Reserved092, DataItemType::Int64(bits)) => Some(*bits),
                _ => None,
            }),
            _ => None,
        });
        assert_eq!(extended, Some(1 << (ActorFlags::Crawling as u32 - 64)));
    }

    #[test]
    fn changing_the_held_slot_or_armor_is_sent_to_viewers() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);
        let stone = server.block_id("minecraft:stone");
        give(&mut server, &alice, 3, stone);

        alice.send(&mut server, equip_packet(runtime, 3, stone));
        server.tick(1);

        let packets = bob.drain(&mut server);
        assert_eq!(equipment_of(&packets, runtime), vec![(1, 3)]);
        assert!(armor_of(&packets, runtime).is_empty());

        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().armor_mut().set(0, helmet());
        server.tick(1);

        let packets = bob.drain(&mut server);
        assert_eq!(armor_of(&packets, runtime), vec![7]);
        assert!(equipment_of(&packets, runtime).is_empty());
    }

    #[test]
    fn a_swing_is_animated_for_viewers_but_not_the_swinger() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);

        alice.send(&mut server, swing_packet(runtime));
        server.tick(1);

        assert_eq!(swings_of(&bob.drain(&mut server), runtime), 1);
        assert_eq!(swings_of(&alice.drain(&mut server), runtime), 0);
    }

    #[test]
    fn a_player_shown_later_gets_the_current_flags_and_equipment() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);
        let stone = server.block_id("minecraft:stone");
        give(&mut server, &alice, 2, stone);
        alice.send(&mut server, equip_packet(runtime, 2, stone));
        start(&mut server, &alice, PlayerActionType::StartSneaking);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().armor_mut().set(0, helmet());
        server.tick(2);
        bob.drain(&mut server);

        let carol = server.connect_undrained("Carol");
        watch(&mut server, &carol);
        server.tick(3);

        let packets = carol.drain(&mut server);
        let spawned = packets
            .iter()
            .find_map(|packet| match packet {
                BedrockProtocol::AddPlayerPacket(add) if add.target_runtime_id.0 == runtime => Some(add),
                _ => None,
            })
            .expect("carol is shown alice");
        assert_ne!(flag_bits(&spawned.entity_data).unwrap() & sneak_bit(), 0);
        assert_eq!(equipment_of(&packets, runtime), vec![(1, 2)]);
        assert_eq!(armor_of(&packets, runtime), vec![7]);
    }

    #[test]
    fn a_spectators_state_is_not_sent_to_players_who_cannot_see_it() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        let runtime = runtime_id(&server, &alice);
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Spectator);
        server.tick(2);
        bob.drain(&mut server);

        start(&mut server, &alice, PlayerActionType::StartSneaking);
        alice.send(&mut server, swing_packet(runtime));
        server.tick(1);

        let packets = bob.drain(&mut server);
        assert!(flags_of(&packets, runtime).is_empty());
        assert_eq!(swings_of(&packets, runtime), 0);
    }

    type InventoryTransactionPacket = <BedrockProtocol as ProtoVersionPackets>::InventoryTransactionPacket;
    type UseOnEntity = <BedrockProtocol as bedrock::protocol::ProtoVersionTypes>::ItemUseOnEntityTransactionData;

    fn attack_packet(target_runtime_id: u64) -> BedrockProtocol {
        BedrockProtocol::InventoryTransactionPacket(
            InventoryTransactionPacket {
                legacy_request_id: 0,
                legacy_set_item_slots: None,
                actions: vec![],
                data: bedrock::protocol::v662::types::InventoryTransactionData::ItemUseOnEntity(UseOnEntity {
                    actor_runtime_id: target_runtime_id,
                    action_type: 1,
                    hotbar_slot: 0,
                    held_item: ItemStack::air().to_descriptor(None),
                    player_position: (0.0, 0.0, 0.0),
                    click_position: (0.0, 0.0, 0.0),
                    hand: 0,
                }),
            }
            .into(),
        )
    }

    fn pass_ticks(server: &mut TestServer, count: usize) {
        for _ in 0..count {
            server.world_mut().run_system_once(crate::server::Server::start_tick).expect("tick counter advances");
            server.tick(1);
        }
    }

    fn place(server: &mut TestServer, client: &FakeClient, feet: Vec3) {
        server.world_mut().get_mut::<Transform>(client.entity).unwrap().position = feet + Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0);
    }

    fn arm(server: &mut TestServer, client: &FakeClient, identifier: &str) {
        let stack = stack_of(server, identifier, 1);
        server.world_mut().get_mut::<PlayerInventory>(client.entity).unwrap().main_mut().set(0, stack);
    }

    fn health_of(server: &TestServer, entity: Entity) -> f32 {
        server.world().get::<crate::player::health::Health>(entity).unwrap().current()
    }

    fn duel() -> (TestServer, FakeClient, FakeClient) {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        place(&mut server, &alice, Vec3::new(0.5, 4.0, 0.5));
        place(&mut server, &bob, Vec3::new(0.5, 4.0, 2.5));
        arm(&mut server, &alice, "minecraft:iron_sword");
        (server, alice, bob)
    }

    #[test]
    fn attacks_hurt_knock_back_and_respect_the_cooldown() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);
        bob.drain(&mut server);

        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 14.0);
        let packets = bob.drain(&mut server);
        assert!(
            packets
                .iter()
                .any(|packet| matches!(packet, BedrockProtocol::SetActorMotionPacket(motion) if motion.motion.2 > 0.3 && motion.motion.1 > 0.3))
        );
        assert!(packets.iter().any(|packet| matches!(packet, BedrockProtocol::ActorEventPacket(_))));

        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 5);
        assert_eq!(health_of(&server, bob.entity), 14.0);

        pass_ticks(&mut server, 5);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 8.0);
    }

    #[test]
    fn attacks_beyond_reach_or_across_dimensions_are_rejected() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);

        place(&mut server, &bob, Vec3::new(0.5, 4.0, 7.5));
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 20.0);

        place(&mut server, &bob, Vec3::new(0.5, 4.0, 3.5));
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 14.0);

        pass_ticks(&mut server, 10);
        place(&mut server, &bob, Vec3::new(0.5, 4.0, 2.5));
        server.world_mut().get_mut::<crate::level::DimensionId>(bob.entity).unwrap().0 = 1;
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 14.0);
    }

    #[test]
    fn spectators_and_the_dead_cannot_attack() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);

        *server.world_mut().get_mut::<Gamemode>(alice.entity).unwrap() = Gamemode::Spectator;
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 20.0);

        *server.world_mut().get_mut::<Gamemode>(alice.entity).unwrap() = Gamemode::Survival;
        kill(&mut server, &alice);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 20.0);
    }

    #[test]
    fn pvp_off_protects_players() {
        let (mut server, alice, bob) = duel();
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().rules.pvp = false;
        let bob_id = runtime_id(&server, &bob);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 20.0);
    }

    #[test]
    fn armor_softens_hits_and_a_killing_blow_still_respawns() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);
        let chestplate = stack_of(&server, "minecraft:diamond_chestplate", 1);
        server.world_mut().get_mut::<PlayerInventory>(bob.entity).unwrap().armor_mut().set(1, chestplate);

        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        let expected = 20.0 - crate::player::combat::reduce_for_armor(6.0, 8.0, 2.0);
        assert!((health_of(&server, bob.entity) - expected).abs() < 1e-4);

        *server.world_mut().get_mut::<crate::player::health::Health>(bob.entity).unwrap() = crate::player::health::Health::with_current(1.0);
        pass_ticks(&mut server, 10);
        bob.drain(&mut server);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 2);
        assert!(server.world().get::<crate::player::health::Dead>(bob.entity).is_some());
        let info = bob.drain(&mut server).into_iter().find_map(|packet| match packet {
            BedrockProtocol::DeathInfoPacket(info) => Some(info.death_cause_message_list.clone()),
            _ => None,
        });
        assert_eq!(info, Some(vec!["Bob".to_string(), "Alice".to_string()]));

        bob.send(&mut server, action_packet(bob_id, PlayerActionType::Respawn, IVec3::ZERO, 0));
        pass_ticks(&mut server, 2);
        assert!(server.world().get::<crate::player::health::Dead>(bob.entity).is_none());
        assert_eq!(health_of(&server, bob.entity), 20.0);
    }

    #[test]
    fn pigs_take_damage_fly_back_and_die() {
        let (mut server, alice, _bob) = duel();
        let context = {
            let mut state = server.world_mut().resource_mut::<ServerState>();
            crate::actor::kind::SpawnContext::new(&mut state, Vec3::new(0.5, 4.0, 2.0), 0)
        };
        let pig_id = context.actor.runtime_id;
        let pig = crate::actor::mob::PIG.spawn_in_world(server.world_mut(), context);
        pass_ticks(&mut server, 1);

        alice.send(&mut server, attack_packet(pig_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, pig), 4.0);
        pass_ticks(&mut server, 5);
        assert!(server.world().get::<Transform>(pig).unwrap().position.z > 2.2);

        pass_ticks(&mut server, 10);
        server.world_mut().get_mut::<Transform>(pig).unwrap().position = Vec3::new(0.5, 4.0, 2.0);
        alice.send(&mut server, attack_packet(pig_id));
        pass_ticks(&mut server, 3);
        assert!(server.world().get_entity(pig).is_err());
    }

    const BED_FOOT: IVec3 = IVec3::new(2, GROUND_TOP + 1, 2);

    fn bed_state_at(server: &TestServer, position: IVec3) -> Option<crate::world::bed::BedState> {
        let block = server.level().get_block(0, position.x, position.y, position.z, 0)?;
        crate::world::bed::BedState::read(server.world().resource::<BlockRegistry>(), block)
    }

    fn put_bed(server: &mut TestServer, foot: IVec3, direction: i32) {
        use crate::world::bed::BedState;
        let state = BedState {
            direction,
            head: false,
            occupied: false,
        };
        let head = foot + crate::world::bed::head_offset(direction);
        let registry = server.world().resource::<BlockRegistry>();
        let (foot_id, head_id) = (state.block_id(registry).unwrap(), BedState { head: true, ..state }.block_id(registry).unwrap());
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        assert!(dimension.set_block(foot.x, foot.y, foot.z, 0, foot_id));
        assert!(dimension.set_block(head.x, head.y, head.z, 0, head_id));
    }

    fn remove_bed(server: &mut TestServer, foot: IVec3, direction: i32) {
        let air = server.block_id("minecraft:air");
        let head = foot + crate::world::bed::head_offset(direction);
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        dimension.set_block(foot.x, foot.y, foot.z, 0, air);
        dimension.set_block(head.x, head.y, head.z, 0, air);
    }

    fn set_night(server: &mut TestServer) {
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().set_time(13000);
    }

    fn use_bed(server: &mut TestServer, client: &FakeClient, position: IVec3) {
        use_item_on(server, client, position, FACE_UP, None);
        server.tick(1);
    }

    fn sleeper(server: &TestServer, client: &FakeClient) -> Option<crate::world::bed::Sleeper> {
        server.world().get::<crate::world::bed::Sleeper>(client.entity).copied()
    }

    fn placed_bed(yaw: f32) -> (TestServer, FakeClient) {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bed_item = stack_of(&server, "minecraft:bed", 2);
        give_stack(&mut server, &alice, 0, bed_item);
        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().rotation = glam::Vec2::new(0.0, yaw);
        let runtime = runtime_id(&server, &alice);
        alice.send(&mut server, equip_packet(runtime, 0, 0));
        use_item_on(&mut server, &alice, BED_FOOT - IVec3::Y, FACE_UP, Some(0));
        server.tick(1);
        (server, alice)
    }

    #[test]
    fn placing_a_bed_fills_both_halves_in_the_facing_direction_and_uses_one_item() {
        use crate::world::bed::BedState;
        for (yaw, direction, head) in [
            (0.0, 0, IVec3::new(2, 4, 3)),
            (90.0, 1, IVec3::new(1, 4, 2)),
            (180.0, 2, IVec3::new(2, 4, 1)),
            (-90.0, 3, IVec3::new(3, 4, 2)),
        ] {
            let (server, alice) = placed_bed(yaw);
            let state = BedState {
                direction,
                head: false,
                occupied: false,
            };
            assert_eq!(bed_state_at(&server, BED_FOOT), Some(state), "foot for yaw {yaw}");
            assert_eq!(bed_state_at(&server, head), Some(BedState { head: true, ..state }), "head for yaw {yaw}");
            assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(0).unwrap().count, 1);
        }
    }

    #[test]
    fn a_bed_is_refused_without_room_for_the_head() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bed_item = stack_of(&server, "minecraft:bed", 2);
        give_stack(&mut server, &alice, 0, bed_item);
        let runtime = runtime_id(&server, &alice);
        alice.send(&mut server, equip_packet(runtime, 0, 0));
        let stone = server.block_id("minecraft:stone");
        {
            let mut level = server.world_mut().resource_mut::<Level>();
            let dimension = level.dimension_mut(0).unwrap();
            assert!(dimension.set_block(2, GROUND_TOP + 1, 3, 0, stone));
        }
        use_item_on(&mut server, &alice, BED_FOOT - IVec3::Y, FACE_UP, Some(0));
        server.tick(1);
        assert!(bed_state_at(&server, BED_FOOT).is_none());
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(0).unwrap().count, 2);
    }

    #[test]
    fn breaking_one_half_removes_the_other_and_drops_a_single_bed() {
        let (mut server, alice) = placed_bed(0.0);
        let head = BED_FOOT + IVec3::Z;
        let block_id = server.level().get_block(0, head.x, head.y, head.z, 0).unwrap();
        server.world_mut().commands().queue(crate::world::block::edit_command(crate::world::block::BlockEdit::new(
            alice.entity,
            crate::world::block::BlockActionKind::Break,
            0,
            head,
            block_id,
            0,
        )));
        server.world_mut().flush();
        server.tick(3);

        assert!(bed_state_at(&server, head).is_none());
        assert!(bed_state_at(&server, BED_FOOT).is_none());
        assert_eq!(dropped_items(&mut server), 1);
    }

    #[test]
    fn using_a_bed_by_day_or_from_afar_explains_why_not() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        put_bed(&mut server, BED_FOOT, 0);
        alice.drain(&mut server);

        use_bed(&mut server, &alice, BED_FOOT);
        assert_eq!(translations(&alice.drain(&mut server)), vec![("tile.bed.noSleep".to_string(), vec![])]);
        assert!(sleeper(&server, &alice).is_none());

        set_night(&mut server);
        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().position = Vec3::new(20.5, 4.0 + crate::player::PLAYER_EYE_HEIGHT, 0.5);
        use_bed(&mut server, &alice, BED_FOOT);
        assert_eq!(translations(&alice.drain(&mut server)), vec![("tile.bed.tooFar".to_string(), vec![])]);
    }

    #[test]
    fn sleeping_marks_the_bed_sets_the_spawn_and_tells_viewers() {
        let mut server = TestServer::new();
        let (alice, bob) = two_watching_players(&mut server);
        put_bed(&mut server, BED_FOOT, 0);
        set_night(&mut server);

        use_bed(&mut server, &alice, BED_FOOT);
        let head = BED_FOOT + IVec3::Z;
        assert_eq!(sleeper(&server, &alice).map(|sleeper| (sleeper.foot, sleeper.head)), Some((BED_FOOT, head)));
        assert_eq!(server.world().get::<PlayerFlags>(alice.entity).unwrap().sleeping, Some(head));
        assert_eq!(
            server.world().get::<SpawnPoint>(alice.entity),
            Some(&SpawnPoint {
                dimension: 0,
                position: head,
                forced: false
            })
        );
        assert!(bed_state_at(&server, BED_FOOT).unwrap().occupied && bed_state_at(&server, head).unwrap().occupied);
        assert_eq!(player_spawn_packets(&alice.drain(&mut server)), vec![(head, 0)]);

        server.tick(1);
        let told_viewers = bob.drain(&mut server).into_iter().any(|packet| match packet {
            BedrockProtocol::SetActorDataPacket(packet) => packet.actor_data.iter().any(|item| matches!(item.data_item_id, ActorDataIDs::BedPosition)),
            _ => false,
        });
        assert!(told_viewers);

        use_bed(&mut server, &bob, BED_FOOT);
        assert_eq!(translations(&bob.drain(&mut server)), vec![("tile.bed.occupied".to_string(), vec![])]);
    }

    #[test]
    fn leaving_the_bed_clears_it_and_a_broken_bed_wakes_the_sleeper() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        put_bed(&mut server, BED_FOOT, 0);
        set_night(&mut server);
        use_bed(&mut server, &alice, BED_FOOT);
        assert!(sleeper(&server, &alice).is_some());

        let runtime = runtime_id(&server, &alice);
        alice.send(&mut server, action_packet(runtime, PlayerActionType::StopSleeping, IVec3::ZERO, 0));
        server.tick(1);
        assert!(sleeper(&server, &alice).is_none());
        assert_eq!(server.world().get::<PlayerFlags>(alice.entity).unwrap().sleeping, None);
        assert!(!bed_state_at(&server, BED_FOOT).unwrap().occupied);

        use_bed(&mut server, &alice, BED_FOOT);
        assert!(sleeper(&server, &alice).is_some());
        remove_bed(&mut server, BED_FOOT, 0);
        server.tick(1);
        assert!(sleeper(&server, &alice).is_none());
    }

    #[test]
    fn the_night_is_skipped_once_everyone_awake_enough_has_slept() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        put_bed(&mut server, BED_FOOT, 0);
        set_night(&mut server);
        server
            .world_mut()
            .resource_mut::<crate::level::world_state::WorldState>()
            .weather
            .set(crate::level::world_state::WeatherKind::Thunder, Some(100_000), &mut rand::rng());
        use_bed(&mut server, &alice, BED_FOOT);

        server.tick(150);
        assert!(sleeper(&server, &alice).is_some());
        assert!(world_state(&server).time > 13000);

        server.world_mut().entity_mut(bob.entity).insert(Gamemode::Spectator);
        for _ in 0..120 {
            server.tick(1);
            if sleeper(&server, &alice).is_none() {
                break;
            }
        }
        assert!(sleeper(&server, &alice).is_none());
        let state = world_state(&server);
        assert!(state.time < 10, "time was {}", state.time);
        assert!(!state.weather.is_raining() && !state.weather.is_thundering());
        assert!(!bed_state_at(&server, BED_FOOT).unwrap().occupied);
        assert_eq!(server.world().get::<PlayerFlags>(alice.entity).unwrap().sleeping, None);
    }

    #[test]
    fn respawning_uses_the_bed_and_falls_back_with_a_message_once_it_is_gone() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        put_bed(&mut server, BED_FOOT, 0);
        set_night(&mut server);
        use_bed(&mut server, &alice, BED_FOOT);
        let runtime = runtime_id(&server, &alice);
        alice.send(&mut server, action_packet(runtime, PlayerActionType::StopSleeping, IVec3::ZERO, 0));
        server.tick(1);
        let world_spawn = server.level().spawn.as_vec3() + Vec3::new(0.5, 0.0, 0.5);

        alice.drain(&mut server);
        respawn(&mut server, &alice);
        let at_bed = feet(&server, &alice);
        assert_ne!(at_bed, world_spawn);
        assert!((at_bed - Vec3::new(2.5, 4.0, 2.5)).length() < 3.0 && at_bed.y == 4.0);
        assert!(translations(&alice.drain(&mut server)).is_empty());

        remove_bed(&mut server, BED_FOOT, 0);
        respawn(&mut server, &alice);
        assert_eq!(feet(&server, &alice), world_spawn);
        assert_eq!(translations(&alice.drain(&mut server)), vec![("tile.bed.notValid".to_string(), vec![])]);
        assert!(server.world().get::<SpawnPoint>(alice.entity).is_none());
    }

    fn effect_packets(packets: &[BedrockProtocol]) -> Vec<(u8, i32, i32, i32, bool)> {
        use bedrock::protocol::v898::packets::MobEffectEvent;
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::MobEffectPacket(effect) => {
                    let event = match effect.event_id {
                        MobEffectEvent::Add => 1,
                        MobEffectEvent::Update => 2,
                        MobEffectEvent::Remove => 3,
                        MobEffectEvent::Invalid => 0,
                    };
                    Some((event, effect.effect_id, effect.effect_amplifier, effect.effect_duration_ticks, effect.show_particles))
                }
                _ => None,
            })
            .collect()
    }

    fn movement_speeds(packets: &[BedrockProtocol]) -> Vec<f32> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::UpdateAttributesPacket(update) => update
                    .attribute_list
                    .iter()
                    .find(|attribute| attribute.attribute_name == "minecraft:movement")
                    .map(|attribute| attribute.current_value),
                _ => None,
            })
            .collect()
    }

    fn set_health(server: &mut TestServer, client: &FakeClient, health: f32) {
        *server.world_mut().get_mut::<crate::player::health::Health>(client.entity).unwrap() = crate::player::health::Health::with_current(health);
        set_food(server, client, 10.0);
    }

    fn effects_of(server: &TestServer, client: &FakeClient) -> Vec<(u8, u8)> {
        server
            .world()
            .get::<Effects>(client.entity)
            .unwrap()
            .iter()
            .map(|(kind, effect)| (kind.id(), effect.amplifier))
            .collect()
    }

    #[test]
    fn effect_command_adds_updates_and_removes_with_packets_and_vanilla_replies() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "effect Alice speed 10 1");
        let packets = alice.drain(&mut server);
        assert_eq!(effect_packets(&packets), vec![(1, 1, 1, 199, true)]);
        let speeds = movement_speeds(&packets);
        assert_eq!(speeds.len(), 1);
        assert!((speeds[0] - 0.14).abs() < 1e-6);
        assert_eq!(
            translations(&packets),
            vec![(
                "commands.effect.success".to_owned(),
                vec!["%potion.moveSpeed".to_owned(), "1".to_owned(), "Alice".to_owned(), "10".to_owned()]
            )]
        );
        assert_eq!(effects_of(&server, &alice), vec![(1, 1)]);

        run_command(&mut server, &alice, "effect Alice speed 20 0 true");
        let packets = alice.drain(&mut server);
        assert_eq!(effect_packets(&packets), vec![(2, 1, 0, 399, false)]);

        run_command(&mut server, &alice, "effect Alice speed 0");
        let packets = alice.drain(&mut server);
        assert_eq!(effect_packets(&packets).iter().map(|packet| (packet.0, packet.1)).collect::<Vec<_>>(), vec![(3, 1)]);
        assert_eq!(movement_speeds(&packets), vec![0.1]);
        assert_eq!(
            translations(&packets),
            vec![("commands.effect.success.removed".to_owned(), vec!["%potion.moveSpeed".to_owned(), "Alice".to_owned()])]
        );
        assert!(effects_of(&server, &alice).is_empty());
    }

    #[test]
    fn effect_clear_removes_everything_and_bad_input_changes_nothing() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        run_command(&mut server, &alice, "effect Bob haste 30");
        run_command(&mut server, &alice, "effect Bob night_vision 30");
        alice.drain(&mut server);
        bob.drain(&mut server);

        for line in [
            "effect Bob nothing 5",
            "effect Bob haste -3",
            "effect Bob haste 5 300",
            "effect Nobody haste 5",
            "effect Bob haste 5 0 maybe",
        ] {
            run_command(&mut server, &alice, line);
        }
        assert_eq!(effects_of(&server, &bob), vec![(3, 0), (16, 0)]);
        assert!(effect_packets(&bob.drain(&mut server)).is_empty());

        run_command(&mut server, &alice, "effect Bob clear");
        let packets = bob.drain(&mut server);
        assert_eq!(effect_packets(&packets).iter().map(|packet| (packet.0, packet.1)).collect::<Vec<_>>(), vec![(3, 3), (3, 16)]);
        assert!(effects_of(&server, &bob).is_empty());
        assert_eq!(
            translations(&alice.drain(&mut server)).last(),
            Some(&("commands.effect.success.removed.all".to_owned(), vec!["Bob".to_owned()]))
        );
    }

    #[test]
    fn effects_expire_and_tell_the_client() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "effect Alice haste 1");
        alice.drain(&mut server);

        server.tick(18);
        assert_eq!(effects_of(&server, &alice), vec![(3, 0)]);
        server.tick(2);
        assert!(effects_of(&server, &alice).is_empty());
        assert_eq!(effect_packets(&alice.drain(&mut server)).iter().map(|packet| (packet.0, packet.1)).collect::<Vec<_>>(), vec![(3, 3)]);
    }

    #[test]
    fn restored_effects_are_announced_once_the_player_is_playing() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        let stored = [crate::level::player_data::StoredEffect {
            id: EffectKind::Speed.id(),
            amplifier: 1,
            duration: 600,
            show_particles: true,
            ambient: false,
        }];
        server.world_mut().entity_mut(alice.entity).insert(Effects::restore(&stored));
        server.tick(1);

        let packets = alice.drain(&mut server);
        assert_eq!(effect_packets(&packets), vec![(1, 1, 1, 599, true)]);
        assert_eq!(movement_speeds(&packets).len(), 1);
    }

    #[test]
    fn regeneration_heals_a_heart_every_fifty_ticks() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        set_health(&mut server, &alice, 10.0);
        run_command(&mut server, &alice, "effect Alice regeneration 10");
        alice.drain(&mut server);

        server.tick(200);
        assert_eq!(health_of(&server, alice.entity), 14.0);
        assert!(effects_of(&server, &alice).is_empty());
    }

    #[test]
    fn poison_stops_at_half_a_heart_but_wither_kills() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        set_health(&mut server, &alice, 3.0);
        run_command(&mut server, &alice, "effect Alice poison 10");
        server.tick(200);
        assert_eq!(health_of(&server, alice.entity), 1.0);
        assert!(server.world().get::<crate::player::health::Dead>(alice.entity).is_none());

        run_command(&mut server, &alice, "effect Alice wither 10");
        server.tick(60);
        assert!(server.world().get::<crate::player::health::Dead>(alice.entity).is_some());
        assert!(effects_of(&server, &alice).is_empty());
        assert!(
            effect_packets(&alice.drain(&mut server))
                .iter()
                .any(|packet| packet.0 == 3 && packet.1 == i32::from(EffectKind::Wither.id()))
        );
    }

    #[test]
    fn instant_effects_heal_or_hurt_on_application_and_resistance_softens_the_hurt() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        set_health(&mut server, &alice, 10.0);

        run_command(&mut server, &alice, "effect Alice instant_health");
        server.tick(2);
        assert_eq!(health_of(&server, alice.entity), 14.0);
        assert!(effects_of(&server, &alice).is_empty());

        run_command(&mut server, &alice, "effect Alice instant_damage");
        server.tick(2);
        assert_eq!(health_of(&server, alice.entity), 8.0);

        run_command(&mut server, &alice, "effect Alice resistance 30 0");
        run_command(&mut server, &alice, "effect Alice instant_damage");
        server.tick(2);
        assert!((health_of(&server, alice.entity) - 3.2).abs() < 1e-5);
    }

    #[test]
    fn dying_clears_the_effects() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "effect Alice speed 30");
        run_command(&mut server, &alice, "effect Alice jump_boost 30");
        alice.drain(&mut server);

        kill(&mut server, &alice);

        assert!(effects_of(&server, &alice).is_empty());
        let removed: Vec<i32> = effect_packets(&alice.drain(&mut server)).iter().filter(|packet| packet.0 == 3).map(|packet| packet.1).collect();
        assert_eq!(removed, vec![1, 8]);
    }

    #[test]
    fn haste_and_mining_fatigue_change_how_long_a_block_takes() {
        let plain = ticks_to_finish_break(None);
        let hasty = ticks_to_finish_break_with(None, Some((EffectKind::Haste, 1)));
        let tired = ticks_to_finish_break_with(None, Some((EffectKind::MiningFatigue, 0)));
        assert!(plain < 400 && hasty < plain && tired > plain, "{hasty} {plain} {tired}");
    }

    #[test]
    fn strength_and_weakness_change_the_damage_dealt() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);
        server.world_mut().get_mut::<Effects>(alice.entity).unwrap().set(EffectKind::Strength, ActiveEffect::new(0, 10_000));
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 11.0);

        pass_ticks(&mut server, 10);
        let mut effects = server.world_mut().get_mut::<Effects>(alice.entity).unwrap();
        effects.remove(EffectKind::Strength);
        effects.set(EffectKind::Weakness, ActiveEffect::new(0, 10_000));
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);
        assert_eq!(health_of(&server, bob.entity), 9.0);
    }

    fn summon_zombie(server: &mut TestServer, client: &FakeClient, at: &str) -> Entity {
        run_command(server, client, &format!("summon zombie {at}"));
        server.tick(1);
        server
            .world_mut()
            .query::<(Entity, &crate::actor::storage::ActorIdentifier)>()
            .iter(server.world())
            .find(|(_, identifier)| identifier.0 == "minecraft:zombie")
            .map(|(entity, _)| entity)
            .expect("zombie summoned")
    }

    fn zombie_arena() -> (TestServer, FakeClient, Entity) {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<crate::player::chunk_view::ChunkView>(alice.entity).unwrap().radius = 2;
        {
            let mut state = server.world_mut().resource_mut::<crate::level::world_state::WorldState>();
            state.daylight_cycle = false;
            state.time = 18000;
            state.rules.do_mob_spawning = false;
        }
        place(&mut server, &alice, Vec3::new(0.5, 4.0, 0.5));
        server.tick(5);
        alice.drain(&mut server);
        let zombie = summon_zombie(&mut server, &alice, "8.5 4 0.5");
        (server, alice, zombie)
    }

    #[test]
    fn a_zombie_chases_a_survival_player_and_hurts_and_knocks_them_back() {
        let (mut server, alice, zombie) = zombie_arena();
        let mut knocked = false;
        let mut swung = false;
        for _ in 0..200 {
            server.tick(1);
            let packets = alice.drain(&mut server);
            knocked |= packets.iter().any(|packet| matches!(packet, BedrockProtocol::SetActorMotionPacket(motion) if motion.motion.1 > 0.3));
            swung |= packets.iter().any(|packet| matches!(packet, BedrockProtocol::AnimatePacket(_)));
            if health_of(&server, alice.entity) < 20.0 {
                break;
            }
        }
        assert_eq!(health_of(&server, alice.entity), 17.0);
        assert!(knocked && swung);
        let position = server.world().get::<Transform>(zombie).unwrap().position;
        assert!((position - Vec3::new(0.5, 4.0, 0.5)).with_y(0.0).length() < 2.5, "zombie at {position}");
    }

    #[test]
    fn zombies_ignore_creative_players() {
        let (mut server, alice, zombie) = zombie_arena();
        *server.world_mut().get_mut::<Gamemode>(alice.entity).unwrap() = Gamemode::Creative;
        server.tick(80);
        assert_eq!(server.world().get::<crate::actor::hostile::Target>(zombie).unwrap().0, None);
        assert!(server.world().get::<Transform>(zombie).unwrap().position.x > 2.5);
        assert_eq!(health_of(&server, alice.entity), 20.0);
    }

    #[test]
    fn peaceful_difficulty_stops_a_zombie() {
        use crate::level::world_state::{Difficulty, WorldState};
        let (mut server, alice, zombie) = zombie_arena();
        server.world_mut().resource_mut::<WorldState>().difficulty = Difficulty::Peaceful;
        server.tick(120);
        assert_eq!(health_of(&server, alice.entity), 20.0);
        assert_eq!(server.world().get::<crate::actor::hostile::Target>(zombie).unwrap().0, None);
        assert!(server.world().get::<Transform>(zombie).unwrap().position.x > 2.5);
    }

    #[test]
    fn a_player_can_kill_a_zombie() {
        let (mut server, alice, zombie) = zombie_arena();
        arm(&mut server, &alice, "minecraft:iron_sword");
        let zombie_id = server.world().get::<ActorId>(zombie).unwrap().runtime_id;
        for _ in 0..4 {
            server.world_mut().get_mut::<Transform>(zombie).unwrap().position = Vec3::new(0.5, 4.0, 2.0);
            alice.send(&mut server, attack_packet(zombie_id));
            pass_ticks(&mut server, 11);
        }
        let health = server.world().get::<crate::player::health::Health>(zombie);
        assert!(health.is_none_or(|health| health.is_dead()));
        assert!(health_of(&server, alice.entity) < 20.0);
    }

    fn orb_values(server: &mut TestServer) -> Vec<i32> {
        let mut values: Vec<i32> = server.world_mut().query::<&crate::actor::orb::ExperienceOrb>().iter(server.world()).map(|orb| orb.value()).collect();
        values.sort_unstable();
        values
    }

    fn spawn_test_orb(server: &mut TestServer, position: Vec3, value: i32) {
        use crate::actor::kind::SpawnContext;
        let mut state = server.world_mut().resource_mut::<ServerState>();
        let context = SpawnContext::new(&mut state, position, 0);
        let entity = crate::actor::orb::ORB_KIND.spawn_in_world(server.world_mut(), context);
        server.world_mut().entity_mut(entity).insert(crate::actor::orb::ExperienceOrb::new(value));
    }

    fn experience_of(server: &TestServer, client: &FakeClient) -> crate::player::experience::Experience {
        *server.world().get::<crate::player::experience::Experience>(client.entity).unwrap()
    }

    fn attribute_values(packets: &[BedrockProtocol]) -> Vec<(String, f32)> {
        packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::UpdateAttributesPacket(update) => Some(update.attribute_list.iter().map(|attribute| (attribute.attribute_name.clone(), attribute.current_value))),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn body_center(server: &TestServer, client: &FakeClient) -> Vec3 {
        server.world().get::<Transform>(client.entity).unwrap().position - Vec3::new(0.0, 0.72, 0.0)
    }

    #[test]
    fn xp_command_adds_points_and_levels_and_syncs_the_attributes() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        alice.drain(&mut server);

        run_command(&mut server, &alice, "xp 5L");
        server.tick(1);
        let packets = alice.drain(&mut server);
        assert!(translations(&packets).contains(&("commands.xp.success.levels".to_owned(), vec!["5".to_owned(), "Alice".to_owned()])));
        let values = attribute_values(&packets);
        assert!(values.contains(&("minecraft:player.level".to_owned(), 5.0)), "{values:?}");
        assert!(values.iter().any(|(name, value)| name == "minecraft:player.experience" && *value == 0.0));

        run_command(&mut server, &alice, "xp 10 Alice");
        server.tick(1);
        let packets = alice.drain(&mut server);
        assert!(translations(&packets).contains(&("commands.xp.success".to_owned(), vec!["10".to_owned(), "Alice".to_owned()])));
        assert_eq!(experience_of(&server, &alice).total(), 65);
        let progress = attribute_values(&packets).into_iter().find(|(name, _)| name == "minecraft:player.experience").unwrap().1;
        assert!((progress - 10.0 / 17.0).abs() < 1e-4);

        run_command(&mut server, &alice, "xp -2L");
        server.tick(1);
        assert!(translations(&alice.drain(&mut server)).contains(&("commands.xp.success.negative.levels".to_owned(), vec!["2".to_owned(), "Alice".to_owned()])));
        assert_eq!(experience_of(&server, &alice).level(), 3);

        run_command(&mut server, &alice, "xp -5");
        server.tick(1);
        assert!(translations(&alice.drain(&mut server)).iter().any(|(key, _)| key == "commands.xp.failure.widthdrawXp"));
        assert_eq!(experience_of(&server, &alice).level(), 3);
    }

    #[test]
    fn joining_sends_the_experience_attributes() {
        let mut server = TestServer::new();
        let alice = server.connect_undrained("Alice");
        let values = attribute_values(&alice.drain(&mut server));
        assert!(values.contains(&("minecraft:player.level".to_owned(), 0.0)));
        assert!(values.contains(&("minecraft:player.experience".to_owned(), 0.0)));
    }

    #[test]
    fn a_nearby_orb_is_collected_after_its_delay() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<ChunkView>(alice.entity).unwrap().radius = 4;
        server.tick(2);
        alice.drain(&mut server);

        let center = body_center(&server, &alice);
        spawn_test_orb(&mut server, center + Vec3::new(0.5, 0.0, 0.0), 9);
        server.tick(5);
        assert_eq!(orb_values(&mut server), vec![9], "still waiting out the pickup delay");

        server.tick(40);
        assert!(orb_values(&mut server).is_empty());
        assert_eq!(experience_of(&server, &alice).total(), 9);
        let packets = alice.drain(&mut server);
        assert!(packets.iter().any(|packet| matches!(packet, BedrockProtocol::TakeItemActorPacket(_))));
        assert!(packets.iter().any(|packet| matches!(packet, BedrockProtocol::LevelEventPacket(event) if event.event_id == 1051)));
        assert!(attribute_values(&packets).contains(&("minecraft:player.level".to_owned(), 1.0)));
    }

    #[test]
    fn an_orb_in_range_drifts_toward_the_player_and_a_far_one_stays() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let center = body_center(&server, &alice);
        spawn_test_orb(&mut server, center + Vec3::new(5.0, 0.0, 0.0), 1);
        spawn_test_orb(&mut server, center + Vec3::new(12.0, 0.0, 0.0), 2);
        server.tick(1);
        let mut query = server.world_mut().query::<(&crate::actor::orb::ExperienceOrb, &Transform)>();
        let positions: Vec<(i32, f32)> = query.iter(server.world()).map(|(orb, transform)| (orb.value(), transform.position.x - center.x)).collect();
        let near = positions.iter().find(|(value, _)| *value == 1).unwrap().1;
        let far = positions.iter().find(|(value, _)| *value == 2).unwrap().1;
        assert!(near < 5.0, "{near}");
        assert!((far - 12.0).abs() < 1e-3, "{far}");
    }

    #[test]
    fn orbs_are_shown_with_their_value_in_the_metadata() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<ChunkView>(alice.entity).unwrap().radius = 4;
        let center = body_center(&server, &alice);
        spawn_test_orb(&mut server, center + Vec3::new(10.0, 0.0, 0.0), 37);
        server.tick(2);

        let added = added_actors(&alice.drain(&mut server));
        let orb = added.iter().find(|actor| actor.actor_type == "minecraft:xp_orb").expect("orb shown");
        assert!(
            orb.actor_data
                .iter()
                .any(|item| matches!((&item.data_item_id, &item.data_item_type), (ActorDataIDs::Value, DataItemType::Int(37))))
        );
    }

    #[test]
    fn nearby_orbs_merge_into_one_and_viewers_hear_about_it() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<ChunkView>(alice.entity).unwrap().radius = 4;
        let center = body_center(&server, &alice) + Vec3::new(14.0, 0.0, 0.0);
        spawn_test_orb(&mut server, center, 3);
        spawn_test_orb(&mut server, center + Vec3::new(0.2, 0.0, 0.0), 4);
        spawn_test_orb(&mut server, center - Vec3::new(3.0, 0.0, 0.0), 5);
        server.tick(2);
        alice.drain(&mut server);

        server.tick(12);
        assert_eq!(orb_values(&mut server), vec![5, 7]);
        assert!(alice.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::SetActorDataPacket(_))));
    }

    #[test]
    fn orbs_despawn_after_their_lifetime() {
        let mut server = TestServer::new();
        spawn_test_orb(&mut server, Vec3::new(40.0, 4.0, 40.0), 1);
        let entity = server
            .world_mut()
            .query::<(bevy_ecs::prelude::Entity, &crate::actor::orb::ExperienceOrb)>()
            .iter(server.world())
            .next()
            .unwrap()
            .0;
        server
            .world_mut()
            .entity_mut(entity)
            .insert(crate::actor::orb::ExperienceOrb::restore(1, crate::actor::orb::ORB_DESPAWN_TICKS - 2));
        server.tick(1);
        assert_eq!(orb_values(&mut server), vec![1]);
        server.tick(2);
        assert!(orb_values(&mut server).is_empty());
    }

    #[test]
    fn dying_drops_orbs_worth_seven_per_level_and_resets_the_level() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<crate::player::experience::Experience>(alice.entity).unwrap().add_levels(10);
        kill(&mut server, &alice);

        assert_eq!(orb_values(&mut server).iter().sum::<i32>(), 70);
        assert_eq!(experience_of(&server, &alice).total(), 0);

        let bob = server.connect("Bob");
        server.world_mut().get_mut::<crate::player::experience::Experience>(bob.entity).unwrap().add_levels(30);
        kill(&mut server, &bob);
        assert_eq!(orb_values(&mut server).iter().sum::<i32>(), 170);
    }

    #[test]
    fn keep_inventory_and_creative_keep_their_experience() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().get_mut::<crate::player::experience::Experience>(alice.entity).unwrap().add_levels(10);
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().rules.keep_inventory = true;
        kill(&mut server, &alice);
        assert!(orb_values(&mut server).is_empty());
        assert_eq!(experience_of(&server, &alice).level(), 10);

        let bob = server.connect("Bob");
        server.world_mut().resource_mut::<crate::level::world_state::WorldState>().rules.keep_inventory = false;
        *server.world_mut().get_mut::<Gamemode>(bob.entity).unwrap() = Gamemode::Creative;
        server.world_mut().get_mut::<crate::player::experience::Experience>(bob.entity).unwrap().add_levels(10);
        kill(&mut server, &bob);
        assert!(orb_values(&mut server).is_empty());
        assert_eq!(experience_of(&server, &bob).level(), 10);
    }

    fn break_ore(server: &mut TestServer, client: &FakeClient, tool: Option<&str>) {
        let diamond = server.block_id("minecraft:diamond_ore");
        let stack = tool.map_or_else(ItemStack::air, |tool| stack_of(server, tool, 1));
        give_stack(server, client, 0, stack);
        server.world_mut().write_message(crate::world::block::BlockBreakMessage {
            entity: client.entity,
            position: IVec3::new(3, GROUND_TOP + 1, 3),
            block_id: diamond,
        });
        server.tick(1);
    }

    #[test]
    fn mining_ore_with_the_right_tool_drops_orbs_in_survival_only() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");

        break_ore(&mut server, &alice, None);
        assert!(orb_values(&mut server).is_empty(), "bare hands do not harvest diamond");

        break_ore(&mut server, &alice, Some("minecraft:iron_pickaxe"));
        let total: i32 = orb_values(&mut server).iter().sum();
        assert!((3..=7).contains(&total), "{total}");

        let bob = server.connect("Bob");
        *server.world_mut().get_mut::<Gamemode>(bob.entity).unwrap() = Gamemode::Creative;
        let before = orb_values(&mut server).len();
        break_ore(&mut server, &bob, Some("minecraft:iron_pickaxe"));
        assert_eq!(orb_values(&mut server).len(), before);
    }

    fn strike_pig(server: &mut TestServer, source: crate::player::health::DamageSource) {
        let pig = server
            .world_mut()
            .query_filtered::<bevy_ecs::prelude::Entity, (bevy_ecs::prelude::With<crate::player::health::Health>, bevy_ecs::prelude::Without<crate::player::Player>)>()
            .iter(server.world())
            .next()
            .expect("pig exists");
        let id = server.world_mut().resource_mut::<crate::player::health::DamageIds>().allocate();
        server.world_mut().write_message(crate::player::health::DamageRequest {
            id,
            entity: pig,
            amount: 100.0,
            source,
        });
        server.tick(2);
    }

    #[test]
    fn mobs_killed_by_a_player_drop_orbs_and_other_deaths_do_not() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        run_command(&mut server, &alice, "summon pig 8 4 8");
        server.tick(2);
        strike_pig(&mut server, crate::player::health::DamageSource::Generic);
        assert!(orb_values(&mut server).is_empty());

        run_command(&mut server, &alice, "summon pig 8 4 8");
        server.tick(2);
        strike_pig(&mut server, crate::player::health::DamageSource::Player(alice.entity));
        let total: i32 = orb_values(&mut server).iter().sum();
        assert!((1..=3).contains(&total), "{total}");
    }

    #[test]
    fn efficiency_shortens_the_break_time() {
        let plain = ticks_to_finish_break_using(Some("minecraft:stone_shovel"), None, 0);
        let efficient = ticks_to_finish_break_using(Some("minecraft:stone_shovel"), None, 3);
        assert!(efficient < plain, "{efficient} vs {plain}");
    }

    fn durable(server: &TestServer, identifier: &str, damage: i32) -> ItemStack {
        let mut stack = stack_of(server, identifier, 1);
        stack.edit_data(|data| data.damage = damage);
        stack
    }

    fn mine_ground(server: &mut TestServer, client: &FakeClient) {
        let runtime = runtime_id(server, client);
        let target = IVec3::new(0, GROUND_TOP, 0);
        client.send(server, action_packet(runtime, PlayerActionType::StartDestroyBlock, target, FACE_UP));
        for _ in 0..400 {
            server.tick(1);
            if server.world().get::<BlockBreaking>(client.entity).unwrap().current.is_none() {
                break;
            }
        }
        client.send(server, action_packet(runtime, PlayerActionType::PredictDestroyBlock, target, FACE_UP));
        server.tick(1);
    }

    #[test]
    fn mining_in_survival_wears_the_tool_and_syncs_the_slot() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Survival);
        let shovel = durable(&server, "minecraft:stone_shovel", 4);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, shovel);
        alice.drain(&mut server);

        mine_ground(&mut server, &alice);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.held_item().damage(), 5);
        let synced = alice.drain(&mut server).into_iter().find_map(|packet| match packet {
            BedrockProtocol::InventorySlotPacket(packet) if packet.slot == 0 => Some(packet.item),
            _ => None,
        });
        let descriptor = synced.expect("the worn slot is sent");
        let stack = ItemStack::from_network(
            descriptor.id,
            descriptor.stack_size,
            descriptor.aux_value,
            descriptor.block_runtime_id as i32,
            &descriptor.user_data_buffer,
        );
        assert_eq!(stack.damage(), 5);
    }

    #[test]
    fn a_tool_at_its_last_point_breaks_and_leaves_the_slot_empty() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Survival);
        let shovel = durable(&server, "minecraft:stone_shovel", 130);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, shovel);

        mine_ground(&mut server, &alice);

        assert!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().is_empty());
    }

    #[test]
    fn creative_mining_does_not_wear_tools() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let shovel = durable(&server, "minecraft:stone_shovel", 4);
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, shovel);
        let runtime = runtime_id(&server, &alice);
        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, IVec3::new(0, GROUND_TOP, 0), FACE_UP));
        server.tick(1);

        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().damage(), 4);
    }

    #[test]
    fn attacking_wears_the_weapon_and_the_victims_armor() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);
        let helmet = stack_of(&server, "minecraft:iron_helmet", 1);
        server.world_mut().get_mut::<PlayerInventory>(bob.entity).unwrap().armor_mut().set(0, helmet);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);

        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().held_item().damage(), 1);
        assert_eq!(server.world().get::<PlayerInventory>(bob.entity).unwrap().armor().get(0).unwrap().damage(), 1);
    }

    #[test]
    fn sharpness_adds_to_the_damage_dealt() {
        let (mut server, alice, bob) = duel();
        let bob_id = runtime_id(&server, &bob);
        let mut sword = stack_of(&server, "minecraft:iron_sword", 1);
        sword.edit_data(|data| data.enchant(crate::item::item_data::enchantment::SHARPNESS, 3));
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(0, sword);
        alice.send(&mut server, attack_packet(bob_id));
        pass_ticks(&mut server, 1);

        assert_eq!(health_of(&server, bob.entity), 12.0);
    }

    #[test]
    fn inventory_content_carries_the_item_data() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let mut sword = stack_of(&server, "minecraft:iron_sword", 1);
        sword.edit_data(|data| {
            data.custom_name = Some("Blade".to_string());
            data.enchant(crate::item::item_data::enchantment::SHARPNESS, 2);
        });
        server.world_mut().get_mut::<PlayerInventory>(alice.entity).unwrap().main_mut().set(3, sword.clone());
        alice.drain(&mut server);

        server
            .world_mut()
            .run_system_once(|mut players: Query<(&mut Session, &PlayerInventory)>| {
                for (mut session, inventory) in &mut players {
                    crate::network::handler::inventory::resync(&mut session, inventory);
                }
            })
            .unwrap();

        let content = alice
            .drain(&mut server)
            .into_iter()
            .find_map(|packet| match packet {
                BedrockProtocol::InventoryContentPacket(packet) if packet.inventory_id == ContainerID::INVENTORY.0 as u32 => Some(packet.slots),
                _ => None,
            })
            .expect("content is sent");
        let descriptor = &content[3];
        let decoded = ItemStack::from_network(
            descriptor.id,
            descriptor.stack_size,
            descriptor.aux_value,
            descriptor.block_runtime_id as i32,
            &descriptor.user_data_buffer,
        );
        assert_eq!(decoded, sword);
    }

    fn bucket_player(gamemode: Gamemode, identifier: &str) -> (TestServer, FakeClient) {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        *server.world_mut().get_mut::<Gamemode>(alice.entity).unwrap() = gamemode;
        server.world_mut().get_mut::<ChunkView>(alice.entity).unwrap().radius = 4;
        load_chunks_around_origin(&mut server);
        place(&mut server, &alice, Vec3::new(0.5, GROUND_TOP as f32 + 1.0, 0.5));
        let bucket = stack_of(&server, identifier, 1);
        give_stack(&mut server, &alice, 0, bucket);
        (server, alice)
    }

    fn load_chunks_around_origin(server: &mut TestServer) {
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        for x in -1..=1 {
            for z in -1..=1 {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.loaded_chunks().count() < 9 {
            dimension.tick();
            std::thread::yield_now();
        }
    }

    fn set_world_block(server: &mut TestServer, position: IVec3, block: i32) {
        let mut level = server.world_mut().resource_mut::<Level>();
        assert!(level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, block));
    }

    fn held_identifier(server: &TestServer, client: &FakeClient) -> String {
        let held = server.world().get::<PlayerInventory>(client.entity).unwrap().held_item().id;
        server.world().resource::<ItemRegistry>().identifier(held).unwrap().to_string()
    }

    fn fluid_in_world(server: &TestServer, position: IVec3) -> Option<(LiquidType, u8)> {
        let registry = server.world().resource::<BlockRegistry>();
        let liquid = crate::world::fluid::liquid_at(server.level().dimension(0)?, registry, position)?;
        Some((liquid.flow.liquid, liquid.depth))
    }

    fn water_of(depth: u8) -> (LiquidType, u8) {
        (vanilla_liquid::WATER, depth)
    }

    fn use_on(server: &mut TestServer, client: &FakeClient, position: IVec3, face: i32) {
        use_item_on(server, client, position, face, None);
        server.tick(1);
    }

    const POOL: IVec3 = IVec3::new(2, GROUND_TOP + 1, 2);

    #[test]
    fn a_survival_bucket_picks_up_a_source_and_places_it_back() {
        let (mut server, alice) = bucket_player(Gamemode::Survival, "minecraft:bucket");
        let water_block = server.block_id("minecraft:water");
        let air = server.block_id("minecraft:air");
        set_world_block(&mut server, POOL, water_block);

        use_on(&mut server, &alice, POOL, FACE_UP);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(air));
        assert_eq!(held_identifier(&server, &alice), "minecraft:water_bucket");

        use_on(&mut server, &alice, POOL - IVec3::Y, FACE_UP);
        assert_eq!(fluid_in_world(&server, POOL), Some(water_of(0)));
        assert_eq!(held_identifier(&server, &alice), "minecraft:bucket");

        server.tick(60);
        assert_eq!(fluid_in_world(&server, POOL + IVec3::X), Some(water_of(1)));
        assert_eq!(fluid_in_world(&server, POOL + IVec3::X * 3), Some(water_of(3)));
    }

    #[test]
    fn a_creative_bucket_is_not_swapped() {
        let (mut server, alice) = bucket_player(Gamemode::Creative, "minecraft:bucket");
        let lava = server.block_id("minecraft:lava");
        let air = server.block_id("minecraft:air");
        set_world_block(&mut server, POOL, lava);
        use_on(&mut server, &alice, POOL, FACE_UP);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(air));
        assert_eq!(held_identifier(&server, &alice), "minecraft:bucket");

        let lava_bucket = stack_of(&server, "minecraft:lava_bucket", 1);
        give_stack(&mut server, &alice, 0, lava_bucket);
        use_on(&mut server, &alice, POOL - IVec3::Y, FACE_UP);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(lava));
        assert_eq!(held_identifier(&server, &alice), "minecraft:lava_bucket");
    }

    #[test]
    fn flowing_water_is_not_picked_up() {
        let (mut server, alice) = bucket_player(Gamemode::Survival, "minecraft:bucket");
        let flowing = server
            .world()
            .resource::<BlockRegistry>()
            .get_block_id_with_states("minecraft:flowing_water", &[("liquid_depth", crate::block::state::block_state::BlockState::Int(3))])
            .unwrap();
        set_world_block(&mut server, POOL, flowing);
        use_on(&mut server, &alice, POOL, FACE_UP);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(flowing));
        assert_eq!(held_identifier(&server, &alice), "minecraft:bucket");
    }

    #[test]
    fn clicking_the_air_raycasts_through_fluids_and_to_the_floor() {
        use crate::network::handler::item_use::ItemUseKind;
        let (mut server, alice) = bucket_player(Gamemode::Survival, "minecraft:bucket");
        server.world_mut().get_mut::<Transform>(alice.entity).unwrap().rotation = glam::Vec2::new(90.0, 0.0);
        let spot = IVec3::new(0, GROUND_TOP + 1, 0);
        let water = server.block_id("minecraft:water");
        let air = server.block_id("minecraft:air");
        set_world_block(&mut server, spot, water);

        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(1);
        assert_eq!(server.level().get_block(0, spot.x, spot.y, spot.z, 0), Some(air));
        assert_eq!(held_identifier(&server, &alice), "minecraft:water_bucket");

        use_item(&mut server, &alice, ItemUseKind::Start);
        server.tick(1);
        assert_eq!(fluid_in_world(&server, spot), Some(water_of(0)));
        assert_eq!(held_identifier(&server, &alice), "minecraft:bucket");
    }

    #[test]
    fn water_from_a_bucket_turns_a_lava_source_into_obsidian() {
        let (mut server, alice) = bucket_player(Gamemode::Survival, "minecraft:water_bucket");
        let lava = server.block_id("minecraft:lava");
        let obsidian = server.block_id("minecraft:obsidian");
        set_world_block(&mut server, POOL, lava);
        use_on(&mut server, &alice, POOL - IVec3::Y, FACE_UP);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(lava), "a bucket does not replace the other fluid");
        use_on(&mut server, &alice, POOL + IVec3::X - IVec3::Y, FACE_UP);
        server.tick(40);
        assert_eq!(server.level().get_block(0, POOL.x, POOL.y, POOL.z, 0), Some(obsidian));
    }

    const TABLE_POSITION: IVec3 = IVec3::new(2, GROUND_TOP + 1, 0);

    fn place_workbench(server: &mut TestServer) {
        let table = server.block_id("minecraft:crafting_table");
        let mut level = server.world_mut().resource_mut::<Level>();
        assert!(level.dimension_mut(0).unwrap().set_block(TABLE_POSITION.x, TABLE_POSITION.y, TABLE_POSITION.z, 0, table));
    }

    fn open_workbench(server: &mut TestServer, client: &FakeClient) {
        use_item_on(server, client, TABLE_POSITION, FACE_UP, None);
        server.tick(1);
    }

    fn table_recipe(server: &TestServer) -> u32 {
        let items = server.world().resource::<ItemRegistry>();
        let table = items.get("minecraft:crafting_table").unwrap();
        items.recipes().iter().find(|recipe| recipe.output.id == table).unwrap().network_id
    }

    fn fill_grid(server: &mut TestServer, client: &FakeClient, slots: &[usize], stack: &ItemStack) {
        let mut world = server.world_mut().entity_mut(client.entity);
        let mut inventory = world.get_mut::<PlayerInventory>().unwrap();
        for slot in slots {
            inventory.craft_mut().set(*slot, stack.clone());
        }
    }

    fn craft_request(server: &TestServer, client: &FakeClient, recipe: u32, times: i8, grid_slots: &[usize], consumed: i8, takes: i8) -> BedrockProtocol {
        let inventory = server.world().get::<PlayerInventory>(client.entity).unwrap();
        let mut actions = vec![ItemStackRequestActionType::CraftRecipe {
            recipe_network_id: recipe,
            number_of_requested_crafts: times,
        }];
        #[allow(deprecated)]
        actions.push(ItemStackRequestActionType::CraftResults {
            result_items: Vec::new(),
            times_crafted: times,
        });
        for slot in grid_slots {
            actions.push(ItemStackRequestActionType::Consume {
                amount: consumed,
                source: slot_info(ContainerEnumName::CraftingInputContainer, 32 + *slot as i8, inventory.craft().stack_id(*slot)),
            });
        }
        actions.push(ItemStackRequestActionType::Take {
            amount: takes,
            source: slot_info(ContainerEnumName::CreatedOutputContainer, 50, 0),
            destination: slot_info(ContainerEnumName::HotbarContainer, 0, 0),
        });

        BedrockProtocol::ItemStackRequestPacket(
            ItemStackRequestPacket {
                requests: vec![RequestsEntry {
                    client_request_id: 9,
                    actions,
                    strings_to_filter: Vec::new(),
                    strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
                }],
            }
            .into(),
        )
    }

    fn request_succeeded(packets: &[BedrockProtocol]) -> bool {
        packets.iter().any(|packet| match packet {
            BedrockProtocol::ItemStackResponsePacket(response) => response.responses.iter().all(|info| matches!(info.result, ItemStackNetResult::Success)) && !response.responses.is_empty(),
            _ => false,
        })
    }

    #[test]
    fn right_clicking_a_crafting_table_opens_the_workbench() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_workbench(&mut server);
        alice.drain(&mut server);

        open_workbench(&mut server, &alice);

        let opened = alice
            .drain(&mut server)
            .iter()
            .any(|packet| matches!(packet, BedrockProtocol::ContainerOpenPacket(open) if matches!(open.container_type, ContainerType::Workbench)));
        assert!(opened);
        assert!(server.world().get::<crate::world::workbench::OpenWorkbench>(alice.entity).is_some());
    }

    #[test]
    fn crafting_consumes_the_grid_and_hands_over_the_output() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_workbench(&mut server);
        open_workbench(&mut server, &alice);
        let planks = stack_of(&server, "minecraft:oak_planks", 2);
        fill_grid(&mut server, &alice, &[0, 1, 3, 4], &planks);
        alice.drain(&mut server);
        let recipe = table_recipe(&server);

        let request = craft_request(&server, &alice, recipe, 1, &[0, 1, 3, 4], 1, 1);
        alice.send(&mut server, request);
        server.tick(1);

        assert!(request_succeeded(&alice.drain(&mut server)));
        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.main().get(0).map(|stack| stack.count), Some(1));
        assert_eq!(inventory.main().get(0).map(|stack| stack.id), server.world().resource::<ItemRegistry>().get("minecraft:crafting_table"));
        assert!(inventory.craft().slots().iter().filter(|stack| !stack.is_empty()).all(|stack| stack.count == 1));
        assert_eq!(inventory.craft().slots().iter().filter(|stack| !stack.is_empty()).count(), 4);
    }

    #[test]
    fn crafting_from_a_grid_that_does_not_match_is_refused() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_workbench(&mut server);
        open_workbench(&mut server, &alice);
        let planks = stack_of(&server, "minecraft:oak_planks", 1);
        fill_grid(&mut server, &alice, &[0, 1, 3], &planks);
        alice.drain(&mut server);
        let recipe = table_recipe(&server);

        let request = craft_request(&server, &alice, recipe, 1, &[0, 1, 3], 1, 1);
        alice.send(&mut server, request);
        server.tick(1);

        assert!(!request_succeeded(&alice.drain(&mut server)));
        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert!(inventory.main().get(0).unwrap().is_empty());
        assert_eq!(inventory.craft().slots().iter().filter(|stack| !stack.is_empty()).count(), 3);
    }

    #[test]
    fn skipping_the_consumption_does_not_give_free_items() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_workbench(&mut server);
        open_workbench(&mut server, &alice);
        let planks = stack_of(&server, "minecraft:oak_planks", 1);
        fill_grid(&mut server, &alice, &[0, 1, 3, 4], &planks);
        alice.drain(&mut server);
        let recipe = table_recipe(&server);

        let request = craft_request(&server, &alice, recipe, 1, &[0, 1], 1, 1);
        alice.send(&mut server, request);
        server.tick(1);

        assert!(!request_succeeded(&alice.drain(&mut server)));
        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert!(inventory.main().get(0).unwrap().is_empty());
        assert_eq!(inventory.craft().slots().iter().filter(|stack| !stack.is_empty()).count(), 4);
    }

    #[test]
    fn closing_the_workbench_returns_the_grid_to_the_inventory() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_workbench(&mut server);
        open_workbench(&mut server, &alice);
        let planks = stack_of(&server, "minecraft:oak_planks", 3);
        fill_grid(&mut server, &alice, &[0, 4], &planks);

        alice.send(
            &mut server,
            BedrockProtocol::ContainerClosePacket(
                ContainerClosePacket {
                    container_id: crate::world::workbench::WORKBENCH_WINDOW,
                    container_type: ContainerType::Workbench,
                    server_initiated_close: false,
                }
                .into(),
            ),
        );
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert!(inventory.craft().slots().iter().all(ItemStack::is_empty));
        assert_eq!(inventory.main().get(0).map(|stack| stack.count), Some(6));
        assert!(server.world().get::<crate::world::workbench::OpenWorkbench>(alice.entity).is_none());
    }

    fn give_item(server: &mut TestServer, client: &FakeClient, slot: usize, identifier: &str, count: u16) {
        let stack = stack_of(server, identifier, count);
        give_stack(server, client, slot, stack);
    }

    const FURNACE_POSITION: IVec3 = IVec3::new(2, GROUND_TOP + 1, 0);

    fn place_furnace(server: &mut TestServer, kind: crate::world::furnace::FurnaceKind, lit: bool, state: &crate::world::furnace::FurnaceState) {
        let block = crate::world::furnace::furnace_block_id(server.world().resource::<BlockRegistry>(), kind, lit).unwrap();
        let nbt = crate::world::furnace::furnace_to_nbt(FURNACE_POSITION, kind, state, server.world().resource::<ItemRegistry>(), server.world().resource::<BlockRegistry>());
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        assert!(dimension.set_block(FURNACE_POSITION.x, FURNACE_POSITION.y, FURNACE_POSITION.z, 0, block));
        assert!(dimension.set_block_entity(FURNACE_POSITION.x, FURNACE_POSITION.y, FURNACE_POSITION.z, nbt));
    }

    fn open_furnace(server: &mut TestServer, client: &FakeClient) {
        use_item_on(server, client, FURNACE_POSITION, FACE_UP, None);
        server.tick(1);
    }

    fn furnace_block_state(server: &TestServer) -> (crate::world::furnace::FurnaceKind, bool) {
        let block = server.level().get_block(0, FURNACE_POSITION.x, FURNACE_POSITION.y, FURNACE_POSITION.z, 0).unwrap();
        crate::world::furnace::furnace_block(server.world().resource::<BlockRegistry>(), block).expect("a furnace block")
    }

    fn furnace_slot(server: &TestServer, slot: usize) -> ItemStack {
        let store = server.world().resource::<crate::world::furnace::FurnaceStore>();
        store
            .get(&crate::world::container::ContainerKey::Block(0, FURNACE_POSITION))
            .expect("furnace is tracked")
            .slots
            .get(slot)
            .cloned()
            .unwrap()
    }

    fn furnace_stack_id(server: &TestServer, slot: usize) -> i32 {
        let store = server.world().resource::<crate::world::furnace::FurnaceStore>();
        store
            .get(&crate::world::container::ContainerKey::Block(0, FURNACE_POSITION))
            .expect("furnace is tracked")
            .slots
            .stack_id(slot)
    }

    fn saved_furnace(server: &TestServer) -> Option<crate::world::furnace::FurnaceState> {
        let nbt = server.level().dimension(0).unwrap().get_block_entity(FURNACE_POSITION.x, FURNACE_POSITION.y, FURNACE_POSITION.z)?;
        Some(crate::world::furnace::furnace_from_nbt(nbt, server.world().resource::<ItemRegistry>(), server.level()))
    }

    fn move_request(amount: i8, source: ItemStackRequestSlotInfo<BedrockProtocol>, destination: ItemStackRequestSlotInfo<BedrockProtocol>) -> BedrockProtocol {
        BedrockProtocol::ItemStackRequestPacket(
            ItemStackRequestPacket {
                requests: vec![RequestsEntry {
                    client_request_id: 11,
                    actions: vec![ItemStackRequestActionType::Place { amount, source, destination }],
                    strings_to_filter: Vec::new(),
                    strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
                }],
            }
            .into(),
        )
    }

    fn hotbar_to_furnace(server: &TestServer, client: &FakeClient, hotbar: usize, amount: i8, container: ContainerEnumName, slot: i8) -> BedrockProtocol {
        let stack_id = server.world().get::<PlayerInventory>(client.entity).unwrap().main().stack_id(hotbar);
        move_request(amount, slot_info(ContainerEnumName::HotbarContainer, hotbar as i8, stack_id), slot_info(container, slot, 0))
    }

    fn furnace_close_packet() -> BedrockProtocol {
        BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id: crate::world::furnace::FURNACE_WINDOW,
                container_type: ContainerType::Furnace,
                server_initiated_close: false,
            }
            .into(),
        )
    }

    #[test]
    fn right_clicking_a_furnace_opens_it_with_slots_and_progress() {
        use crate::world::furnace::{FURNACE_WINDOW, FurnaceKind, FurnaceState};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let mut state = FurnaceState::new();
        state.slots.set(0, stack_of(&server, "minecraft:iron_ore", 3));
        state.slots.set(1, stack_of(&server, "minecraft:coal", 2));
        place_furnace(&mut server, FurnaceKind::Furnace, false, &state);
        alice.drain(&mut server);

        open_furnace(&mut server, &alice);

        let packets = alice.drain(&mut server);
        assert!(
            packets
                .iter()
                .any(|packet| matches!(packet, BedrockProtocol::ContainerOpenPacket(open) if open.container_id == FURNACE_WINDOW && matches!(open.container_type, ContainerType::Furnace)))
        );
        let slots: Vec<(u32, u16)> = packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::InventorySlotPacket(slot) if slot.container_id == FURNACE_WINDOW.0 as u32 => Some((slot.slot, slot.item.stack_size)),
                _ => None,
            })
            .collect();
        assert_eq!(slots, vec![(0, 3), (1, 2), (2, 0)]);
        let data = packets.iter().filter(|packet| matches!(packet, BedrockProtocol::ContainerSetDataPacket(_))).count();
        assert_eq!(data, 3);
        assert!(server.world().get::<crate::world::furnace::OpenFurnace>(alice.entity).is_some());
    }

    #[test]
    fn a_blast_furnace_and_a_smoker_open_with_their_own_window_type() {
        use crate::world::furnace::{FurnaceKind, FurnaceState};

        for (kind, expected) in [(FurnaceKind::BlastFurnace, ContainerType::BlastFurnace), (FurnaceKind::Smoker, ContainerType::Smoker)] {
            let mut server = TestServer::new();
            let alice = server.connect("Alice");
            place_furnace(&mut server, kind, false, &FurnaceState::new());
            alice.drain(&mut server);

            open_furnace(&mut server, &alice);

            let opened = alice
                .drain(&mut server)
                .iter()
                .any(|packet| matches!(packet, BedrockProtocol::ContainerOpenPacket(open) if std::mem::discriminant(&open.container_type) == std::mem::discriminant(&expected)));
            assert!(opened);
        }
    }

    #[test]
    fn fuel_and_input_placed_through_requests_start_smelting_and_light_the_block() {
        use crate::world::furnace::{FurnaceKind, FurnaceState};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_furnace(&mut server, FurnaceKind::Furnace, false, &FurnaceState::new());
        give_item(&mut server, &alice, 0, "minecraft:iron_ore", 2);
        give_item(&mut server, &alice, 1, "minecraft:coal", 1);
        open_furnace(&mut server, &alice);
        alice.drain(&mut server);

        let ore = hotbar_to_furnace(&server, &alice, 0, 2, ContainerEnumName::FurnaceIngredientContainer, 0);
        alice.send(&mut server, ore);
        server.tick(1);
        assert!(request_succeeded(&alice.drain(&mut server)));
        assert_eq!(furnace_block_state(&server), (FurnaceKind::Furnace, false));

        let coal = hotbar_to_furnace(&server, &alice, 1, 1, ContainerEnumName::FurnaceFuelContainer, 1);
        alice.send(&mut server, coal);
        server.tick(1);
        assert!(request_succeeded(&alice.drain(&mut server)));
        assert_eq!(furnace_block_state(&server), (FurnaceKind::Furnace, true));
        assert!(furnace_slot(&server, 1).is_empty());

        server.tick(10);
        let progress: Vec<(i32, i32)> = alice
            .drain(&mut server)
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::ContainerSetDataPacket(data) => Some((data.id, data.value)),
                _ => None,
            })
            .collect();
        assert!(progress.contains(&(0, 11)), "{progress:?}");
        assert!(progress.contains(&(1, 1590)), "{progress:?}");

        server.tick(189);
        assert_eq!(furnace_slot(&server, 2).count, 1);
        assert_eq!(furnace_slot(&server, 0).count, 1);
        assert_eq!(furnace_slot(&server, 2).id, server.world().resource::<ItemRegistry>().get("minecraft:iron_ingot").unwrap());
    }

    #[test]
    fn the_smelted_output_can_be_taken_but_nothing_can_be_put_in_its_slot() {
        use crate::world::furnace::{FurnaceKind, FurnaceState};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let mut state = FurnaceState::new();
        state.slots.set(2, stack_of(&server, "minecraft:iron_ingot", 3));
        place_furnace(&mut server, FurnaceKind::Furnace, false, &state);
        give_item(&mut server, &alice, 0, "minecraft:iron_ingot", 5);
        open_furnace(&mut server, &alice);
        alice.drain(&mut server);

        let put = hotbar_to_furnace(&server, &alice, 0, 1, ContainerEnumName::FurnaceResultContainer, 2);
        alice.send(&mut server, put);
        server.tick(1);
        assert!(!request_succeeded(&alice.drain(&mut server)));
        assert_eq!(furnace_slot(&server, 2).count, 3);

        let source = slot_info(ContainerEnumName::FurnaceResultContainer, 2, furnace_stack_id(&server, 2));
        alice.send(&mut server, take_request(3, source, slot_info(ContainerEnumName::HotbarContainer, 4, 0)));
        server.tick(1);

        assert!(request_succeeded(&alice.drain(&mut server)));
        assert!(furnace_slot(&server, 2).is_empty());
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(4).map(|stack| stack.count), Some(3));
    }

    #[test]
    fn only_fuel_goes_into_the_fuel_slot_and_only_smeltables_into_the_input() {
        use crate::world::furnace::{FurnaceKind, FurnaceState};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_furnace(&mut server, FurnaceKind::BlastFurnace, false, &FurnaceState::new());
        give_item(&mut server, &alice, 0, "minecraft:apple", 4);
        give_item(&mut server, &alice, 1, "minecraft:sand", 4);
        open_furnace(&mut server, &alice);
        alice.drain(&mut server);

        for (hotbar, container, slot) in [
            (0, ContainerEnumName::FurnaceFuelContainer, 1),
            (0, ContainerEnumName::BlastFurnaceIngredientContainer, 0),
            (1, ContainerEnumName::BlastFurnaceIngredientContainer, 0),
        ] {
            let request = hotbar_to_furnace(&server, &alice, hotbar, 1, container, slot);
            alice.send(&mut server, request);
            server.tick(1);
            assert!(!request_succeeded(&alice.drain(&mut server)));
        }

        assert!(furnace_slot(&server, 0).is_empty());
        assert!(furnace_slot(&server, 1).is_empty());
        assert_eq!(server.world().get::<PlayerInventory>(alice.entity).unwrap().main().get(0).map(|stack| stack.count), Some(4));
    }

    #[test]
    fn closing_an_idle_furnace_saves_it_and_reopening_restores_it() {
        use crate::world::furnace::{FurnaceKind, FurnaceState, FurnaceStore};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        place_furnace(&mut server, FurnaceKind::Furnace, false, &FurnaceState::new());
        give_item(&mut server, &alice, 0, "minecraft:sand", 6);
        open_furnace(&mut server, &alice);
        let request = hotbar_to_furnace(&server, &alice, 0, 6, ContainerEnumName::FurnaceIngredientContainer, 0);
        alice.send(&mut server, request);
        alice.send(&mut server, furnace_close_packet());
        server.tick(2);

        assert!(server.world().get::<crate::world::furnace::OpenFurnace>(alice.entity).is_none());
        assert!(server.world().resource::<FurnaceStore>().is_empty());
        assert_eq!(saved_furnace(&server).unwrap().slots.get(0).map(|stack| stack.count), Some(6));

        alice.drain(&mut server);
        open_furnace(&mut server, &alice);
        let restored: Vec<u16> = alice
            .drain(&mut server)
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::InventorySlotPacket(slot) if slot.slot == 0 => Some(slot.item.stack_size),
                _ => None,
            })
            .collect();
        assert_eq!(restored, vec![6]);
    }

    #[test]
    fn a_furnace_keeps_burning_after_it_is_closed_and_goes_dark_when_done() {
        use crate::world::furnace::{FurnaceKind, FurnaceState, FurnaceStore};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let mut state = FurnaceState::new();
        state.slots.set(0, stack_of(&server, "minecraft:iron_ore", 1));
        state.slots.set(1, stack_of(&server, "minecraft:stick", 1));
        place_furnace(&mut server, FurnaceKind::Furnace, false, &state);
        open_furnace(&mut server, &alice);
        alice.send(&mut server, furnace_close_packet());
        server.tick(2);

        assert_eq!(furnace_block_state(&server), (FurnaceKind::Furnace, true));
        assert_eq!(server.world().resource::<FurnaceStore>().len(), 1);

        server.tick(120);

        assert_eq!(furnace_block_state(&server), (FurnaceKind::Furnace, false));
        assert!(server.world().resource::<FurnaceStore>().is_empty());
        let saved = saved_furnace(&server).unwrap();
        assert_eq!(saved.slots.get(0).map(|stack| stack.count), Some(1));
        assert!(saved.slots.get(1).unwrap().is_empty());
        assert_eq!((saved.burn_time, saved.cook_time), (0, 98));
    }

    #[test]
    fn a_burning_furnace_in_a_freshly_loaded_chunk_resumes() {
        use crate::world::furnace::{FurnaceKind, FurnaceState, FurnaceStore};

        let mut server = TestServer::new();
        let mut state = FurnaceState::new();
        state.slots.set(0, stack_of(&server, "minecraft:iron_ore", 2));
        state.burn_time = 30;
        state.burn_duration = 100;
        state.cook_time = 190;
        place_furnace(&mut server, FurnaceKind::Smoker, true, &state);
        server.world_mut().resource_mut::<FurnaceStore>().forget_known_chunks();

        server.tick(25);
        assert_eq!(server.world().resource::<FurnaceStore>().len(), 1);

        server.tick(40);
        assert!(server.world().resource::<FurnaceStore>().is_empty());
        assert_eq!(furnace_block_state(&server), (FurnaceKind::Smoker, false));
        assert_eq!(saved_furnace(&server).unwrap().slots.get(0).map(|stack| stack.count), Some(2));
    }

    #[test]
    fn breaking_a_furnace_drops_its_items_and_closes_it() {
        use crate::world::furnace::{FurnaceKind, FurnaceState};

        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let bob = server.connect("Bob");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Creative);
        let mut state = FurnaceState::new();
        state.slots.set(0, stack_of(&server, "minecraft:sand", 4));
        state.slots.set(2, stack_of(&server, "minecraft:glass", 2));
        place_furnace(&mut server, FurnaceKind::Furnace, true, &state);
        open_furnace(&mut server, &bob);
        bob.drain(&mut server);
        let runtime = runtime_id(&server, &alice);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, FURNACE_POSITION, FACE_UP));
        server.tick(2);

        assert_eq!(dropped_items(&mut server), 2);
        assert!(saved_furnace(&server).is_none());
        assert!(server.world().get::<crate::world::furnace::OpenFurnace>(bob.entity).is_none());
        assert!(bob.drain(&mut server).iter().any(|packet| matches!(packet, BedrockProtocol::ContainerClosePacket(_))));
    }

    fn request_sub_chunk(server: &mut TestServer, client: &FakeClient, sub_y: i32) -> bedrock::protocol::v2193::packets::SubChunkDataEntry<BedrockProtocol> {
        use bedrock::protocol::v662::types::SubChunkPosOffset;
        client.send(
            server,
            BedrockProtocol::SubChunkRequestPacket(
                bedrock::protocol::v1001::packets::SubChunkRequestPacket {
                    dimension_type: 0,
                    sub_chunk_pos_offsets: vec![SubChunkPosOffset {
                        offset_x: 0,
                        offset_y: 0,
                        offset_z: 0,
                    }],
                    center_pos: (0, sub_y, 0),
                }
                .into(),
            ),
        );
        server.tick(1);
        client
            .drain(server)
            .into_iter()
            .find_map(|packet| match packet {
                BedrockProtocol::SubChunkPacket(packet) => packet.sub_chunk_data.into_iter().next(),
                _ => None,
            })
            .expect("sub chunk response")
    }

    #[test]
    fn sub_chunk_response_carries_heightmaps() {
        use bedrock::protocol::v2193::packets::HeightMapDataType;
        let mut server = TestServer::new();
        server.world_mut().resource_mut::<NetworkConfig>().chunks.subchunks = true;
        let client = server.connect("Alice");
        let ground = i32::from(server.level().dimension(0).unwrap().get_chunk(0, 0).unwrap().height(0, 0)) - 64;
        let ground_sub = (ground - 1).div_euclid(16);

        let at_ground = request_sub_chunk(&mut server, &client, ground_sub);
        assert_eq!(at_ground.height_map_data_type, HeightMapDataType::HasData);
        let expected = ((ground - 1) - ground_sub * 16) as i8;
        assert!(at_ground.height_map_data.unwrap().runs.iter().flatten().all(|value| *value == expected));

        let above = request_sub_chunk(&mut server, &client, ground_sub + 1);
        assert_eq!(above.height_map_data_type, HeightMapDataType::AllTooLow);
        assert!(above.height_map_data.is_none());

        let below = request_sub_chunk(&mut server, &client, ground_sub - 1);
        assert_eq!(below.height_map_data_type, HeightMapDataType::AllTooHigh);
    }

    #[test]
    fn sub_chunk_heightmap_follows_block_edits() {
        use bedrock::protocol::v2193::packets::HeightMapDataType;
        let mut server = TestServer::new();
        server.world_mut().resource_mut::<NetworkConfig>().chunks.subchunks = true;
        let client = server.connect("Alice");
        let stone = server.block_id("minecraft:stone");
        let air = server.block_id("minecraft:air");
        let top = i32::from(server.level().dimension(0).unwrap().get_chunk(0, 0).unwrap().height(0, 0)) - 64;
        let sub = top.div_euclid(16);

        server.world_mut().resource_mut::<Level>().dimension_mut(0).unwrap().set_block(3, top + 2, 5, 0, stone);
        let raised = request_sub_chunk(&mut server, &client, sub);
        assert_eq!(raised.height_map_data_type, HeightMapDataType::HasData);
        let runs = raised.height_map_data.unwrap().runs;
        assert_eq!(runs[5][3], (top + 2 - sub * 16) as i8);
        assert_eq!(runs[0][0], (top - 1 - sub * 16) as i8);

        server.world_mut().resource_mut::<Level>().dimension_mut(0).unwrap().set_block(3, top + 2, 5, 0, air);
        let lowered = request_sub_chunk(&mut server, &client, sub);
        assert_eq!(lowered.height_map_data.unwrap().runs[5][3], (top - 1 - sub * 16) as i8);
    }
}
