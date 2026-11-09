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
        self.next_connection += 1;
        let id = SessionId::new("test", self.next_connection.to_string(), false);
        let (server, network) = (self.app.world().resource::<ServerConfig>(), self.app.world().resource::<NetworkConfig>());
        let login = login_config(server, network, None, &id);

        let entity = self.app.world_mut().spawn_empty().id();
        self.app.world_mut().entity_mut(entity).insert((
            Session::new(entity, id, login, &Default::default()),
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
        client.drain(self);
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
    use crate::item::item_stack::ItemStack;
    use crate::player::gamemode::Gamemode;
    use crate::player::inventory::PlayerInventory;
    use crate::registry::item_registry::ItemRegistry;
    use bedrock::protocol::ProtoVersionPackets;
    use bedrock::protocol::v662::enums::{ContainerID, PlayerActionType};
    use bedrock::protocol::v662::packets::PlayerActionPacket;
    use bedrock::protocol::v924::enums::TextPacketType;
    use bedrock::protocol::v944::types::NetworkBlockPosition;
    use bedrock::protocol::v975::packets::MobEquipmentPacket;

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
        server
            .world_mut()
            .resource_mut::<bevy_ecs::message::Messages<crate::world::block::BlockActionMessage>>()
            .write(crate::world::block::BlockActionMessage {
                entity: alice.entity,
                action: PlayerActionType::StartItemUseOn,
                position: target - IVec3::Y,
                face: FACE_UP,
                slot: Some(0),
            });
        server.tick(1);

        assert_eq!(server.level().get_block(0, target.x, target.y, target.z, 0), Some(stone));
        assert_eq!(block_updates(&bob.drain(&mut server)), vec![(target, stone as u32)]);

        alice.send(&mut server, action_packet(runtime, PlayerActionType::CreativeDestroyBlock, target, FACE_UP));
        server.tick(1);

        assert_eq!(server.level().get_block(0, target.x, target.y, target.z, 0), Some(air));
        assert_eq!(block_updates(&bob.drain(&mut server)), vec![(target, air as u32)]);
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
        server
            .world_mut()
            .resource_mut::<bevy_ecs::message::Messages<crate::world::block::BlockActionMessage>>()
            .write(crate::world::block::BlockActionMessage {
                entity: alice.entity,
                action: PlayerActionType::StartItemUseOn,
                position: target - IVec3::Y,
                face: FACE_UP,
                slot: Some(0),
            });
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
}
