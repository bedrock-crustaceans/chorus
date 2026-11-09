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
    use crate::chat::{CancelChat, ChatEdit, ChatRequest, ChatSet};
    use crate::command::command_definition::CommandDefinition;
    use crate::command::dispatch::{CancelCommand, CommandExecutedMessage, CommandRequest, CommandSet};
    use crate::entity::components::transform::Transform;
    use crate::item::item_stack::ItemStack;
    use crate::player::Sneaking;
    use crate::player::block_break::BlockBreaking;
    use crate::player::gamemode::Gamemode;
    use crate::player::inventory::Inventory;
    use crate::player::inventory::PlayerInventory;
    use crate::player::spawn::SpawnPoint;
    use crate::registry::command_registry::CommandResult;
    use crate::registry::item_registry::ItemRegistry;
    use crate::world::container::{CHEST_SIZE, CONTAINER_WINDOW, ContainerStore, OpenContainer, chest_from_nbt, chest_to_nbt};
    use bedrock::protocol::ProtoVersionPackets;
    use bedrock::protocol::v662::enums::SpawnPositionType;
    use bedrock::protocol::v662::enums::{ContainerID, PlayerActionType, TextProcessingEventOrigin};
    use bedrock::protocol::v662::packets::{ItemStackRequestPacket, PlayerActionPacket, RequestsEntry};
    use bedrock::protocol::v685::packets::ContainerClosePacket;
    use bedrock::protocol::v729::types::FullContainerName;
    use bedrock::protocol::v924::enums::{ActorDataIDs, TextPacketType};
    use bedrock::protocol::v944::types::NetworkBlockPosition;
    use bedrock::protocol::v975::packets::MobEquipmentPacket;
    use bedrock::protocol::v2168::enums::ItemStackNetResult;
    use bedrock::protocol::v2168::types::ItemStackRequestSlotInfo;
    use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType, ItemStackRequestActionType};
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
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        server.world_mut().entity_mut(alice.entity).insert(Gamemode::Survival);
        let runtime = runtime_id(&server, &alice);
        let target = IVec3::new(0, GROUND_TOP, 0);

        if let Some(identifier) = tool {
            let id = server.world().resource::<ItemRegistry>().get(identifier).expect("tool item exists");
            let stack = ItemStack {
                id,
                count: 1,
                meta: 0,
                block_runtime_id: 0,
            };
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
        inventory.main_mut().set(4, bread);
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

    fn place_chest(server: &mut TestServer, contents: &[(usize, ItemStack)]) {
        let chest = server.block_id("minecraft:chest");
        let mut inventory = Inventory::new(CHEST_SIZE);
        for (slot, stack) in contents {
            inventory.set(*slot, *stack);
        }
        let nbt = chest_to_nbt(CHEST_POSITION, &inventory, server.world().resource::<ItemRegistry>(), server.world().resource::<BlockRegistry>());
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        assert!(dimension.set_block(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z, 0, chest));
        assert!(dimension.set_block_entity(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z, nbt));
    }

    fn saved_chest(server: &TestServer) -> Option<Inventory> {
        let nbt = server.level().dimension(0).unwrap().get_block_entity(CHEST_POSITION.x, CHEST_POSITION.y, CHEST_POSITION.z)?;
        Some(chest_from_nbt(nbt, server.world().resource::<ItemRegistry>(), server.level()))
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
        use_item_on(server, client, CHEST_POSITION, FACE_UP, None);
        server.tick(1);
    }

    fn is_viewing(server: &TestServer, client: &FakeClient) -> bool {
        server.world().get::<OpenContainer>(client.entity).is_some()
    }

    fn chest_stack_id(server: &TestServer, slot: usize) -> i32 {
        server.world().resource::<ContainerStore>().get(&(0, CHEST_POSITION)).expect("chest is open").stack_id(slot)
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
        place_chest(&mut server, &[(0, apples)]);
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
        server.world_mut().entity_mut(alice.entity).insert(Sneaking(true));

        open_chest(&mut server, &alice);

        assert!(!is_viewing(&server, &alice));
        let above = CHEST_POSITION + IVec3::Y;
        assert_eq!(server.level().get_block(0, above.x, above.y, above.z, 0), Some(stone));

        server.world_mut().entity_mut(alice.entity).insert(Sneaking(false));
        open_chest(&mut server, &alice);

        assert!(is_viewing(&server, &alice));
    }

    #[test]
    fn moving_items_out_of_a_chest_updates_the_inventory_and_the_saved_chest() {
        let mut server = TestServer::new();
        let alice = server.connect("Alice");
        let apples = stack_of(&server, "minecraft:apple", 12);
        place_chest(&mut server, &[(0, apples)]);
        open_chest(&mut server, &alice);
        alice.drain(&mut server);

        let source = slot_info(ContainerEnumName::LevelEntityContainer, 0, chest_stack_id(&server, 0));
        let destination = slot_info(ContainerEnumName::HotbarContainer, 2, 0);
        alice.send(&mut server, take_request(5, source, destination));
        server.tick(1);

        let inventory = server.world().get::<PlayerInventory>(alice.entity).unwrap();
        assert_eq!(inventory.main().get(2), Some(&ItemStack { count: 5, ..apples }));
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
        place_chest(&mut server, &[(0, apples)]);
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
        give_stack(&mut server, &alice, 0, apples);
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
        assert!(server.world().resource::<ContainerStore>().get(&(0, CHEST_POSITION)).is_none());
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
        place_chest(&mut server, &[(0, apples)]);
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
}
