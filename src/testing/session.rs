use super::{FLOOR_HEIGHT, PLAYER_NAME, Sent, TestApp};
use crate::actor::fishing::ActiveHook;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, levels};
use crate::network::session::state::SessionState;
use crate::protocol::{BedrockProtocol, ProtoVersionEnums, ProtoVersionTypes};
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::enums::{ContainerID, ItemUseInventoryTransactionType, PlayStatus, PlayerRespawnState, TextProcessingEventOrigin};
use bedrock::protocol::v662::packets::{ItemStackRequestPacket, RequestChunkRadiusPacket, RequestsEntry, RespawnPacket, SetLocalPlayerAsInitializedPacket};
use bedrock::protocol::v662::types::{ActorRuntimeID, InventoryTransactionData};
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v898::packets::{CommandRequestPacket, TextPacket};
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v2168::enums::NewInteractionModel;
use bedrock::protocol::v2168::packets::ResourcePackClientResponsePacket;
use bedrock::protocol::v2168::types::ItemStackRequestSlotInfo;
use bedrock::protocol::v2193::packets::player_auth_input_packet::PerformItemStackRequestData;
use bedrock::protocol::v2193::packets::{ClientPlayMode, InventoryTransactionPacket, PlayerAuthInputPacket};
use bedrock::protocol::v2259::enums::TextPacketType;
use bedrock::protocol::v2259::enums::{ContainerEnumName, ContainerType, ItemStackRequestActionType};
use bedrock::protocol::v2259::enums::{InputMode, PlayerActionType, PlayerAuthInputData};
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use glam::{IVec3, Vec3};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

const SUMMARY_LENGTH: usize = 2048;
const CHAT: &str = "hello from the test client";
const EYE_HEIGHT: f32 = 1.62;
const WALK_STEPS: usize = 10;
const WALK_STEP: f32 = 0.3;
const UP: i32 = 1;
const NO_FACE: i32 = 255;
const CREATED_OUTPUT_SLOT: i8 = 50;

type InputBlockAction = <BedrockProtocol as ProtoVersionTypes>::PlayerBlockActionData;
type InputStackRequest = PerformItemStackRequestData<BedrockProtocol>;
type CommandOriginData = <BedrockProtocol as ProtoVersionTypes>::CommandOriginData;
type CommandOriginType = <BedrockProtocol as ProtoVersionEnums>::CommandOriginType;

struct Client {
    app: TestApp,
    runtime_id: u64,
    position: Vec3,
    client_tick: u64,
    request_id: i32,
}

impl Client {
    fn step(&mut self, ticks: usize) {
        self.app.ticks(ticks);
    }

    fn send(&mut self, packet: BedrockProtocol) {
        self.app.receive(packet);
    }

    fn runtime_id(&self) -> ActorRuntimeID {
        ActorRuntimeID(self.runtime_id)
    }

    fn chat(&mut self, message: &str) {
        self.send(BedrockProtocol::TextPacket(
            TextPacket {
                localize: false,
                message_type: TextPacketType::Chat {
                    player_name: PLAYER_NAME.to_string(),
                    message: message.to_string(),
                },
                sender_xuid: String::new(),
                platform_id: String::new(),
                filtered_message: None,
            }
            .into(),
        ));
    }

    fn command(&mut self, line: &str) {
        self.send(BedrockProtocol::CommandRequestPacket(
            CommandRequestPacket {
                command: line.to_string(),
                command_origin: CommandOriginData {
                    command_type: CommandOriginType::Player,
                    command_uuid: uuid::Uuid::nil(),
                    request_id: String::new(),
                    player_id: 0,
                },
                internal: false,
                version: String::from("latest"),
            }
            .into(),
        ));
    }

    fn input(&mut self, delta: Vec3) {
        self.input_with(delta, None, None);
    }

    fn input_started_using(&mut self) {
        self.input_flagged(Vec3::ZERO, vec![PlayerAuthInputData::StartUsingItem], None, None);
    }

    fn input_with(&mut self, delta: Vec3, item_stack_request: Option<InputStackRequest>, player_block_actions: Option<Vec<InputBlockAction>>) {
        self.input_flagged(delta, vec![], item_stack_request, player_block_actions);
    }

    fn input_flagged(&mut self, delta: Vec3, input_data: Vec<PlayerAuthInputData>, item_stack_request: Option<InputStackRequest>, player_block_actions: Option<Vec<InputBlockAction>>) {
        self.client_tick += 1;
        self.position += delta;
        let eye = self.position + Vec3::Y * EYE_HEIGHT;
        self.send(BedrockProtocol::PlayerAuthInputPacket(
            PlayerAuthInputPacket {
                player_rotation: (0.0, -90.0),
                player_position: (eye.x, eye.y, eye.z),
                move_vector: if delta == Vec3::ZERO { (0.0, 0.0) } else { (0.0, 1.0) },
                player_head_rotation: -90.0,
                input_data,
                input_mode: InputMode::Mouse,
                play_mode: ClientPlayMode::Normal,
                new_interaction_model: NewInteractionModel::Crosshair,
                interact_rotation: (0.0, -90.0),
                client_tick: self.client_tick,
                pos_delta: (delta.x, delta.y, delta.z),
                item_use_transaction: None,
                item_stack_request,
                player_block_actions,
                vehicle_rotation: None,
                client_predicted_vehicle: None,
                analog_move_vector: (0.0, 0.0),
                camera_orientation: (1.0, 0.0, 0.0),
                raw_move_vector: (0.0, 0.0),
            }
            .into(),
        ));
    }

    fn action(&mut self, action: PlayerActionType, position: IVec3, face: i32) {
        let block = NetworkBlockPosition {
            x: position.x,
            y: position.y,
            z: position.z,
        };
        self.send(BedrockProtocol::PlayerActionPacket(
            PlayerActionPacket {
                player_runtime_id: self.runtime_id(),
                action,
                block_position: block.clone(),
                result_pos: block,
                face,
            }
            .into(),
        ));
    }

    fn creative_network_id(&self, identifier: &str) -> u32 {
        let items = self.app.world().resource::<ItemRegistry>();
        let id = items.get(identifier).unwrap_or_else(|| panic!("no item {identifier}"));
        items
            .to_creative_packet()
            .contents
            .iter()
            .find(|content| content.item_instance.id as i16 == id && content.item_instance.aux_value == 0)
            .map(|content| content.creative_net_id)
            .unwrap_or_else(|| panic!("{identifier} is not in the creative list"))
    }

    fn take_creative(&mut self, identifier: &str, hotbar: i8) {
        let slot = |container, slot, raw_id| ItemStackRequestSlotInfo {
            container_name: FullContainerName { container, dynamic_id: None },
            slot,
            raw_id,
        };
        self.request_id -= 2;
        let items = self.app.world().resource::<ItemRegistry>();
        let stack = items.get(identifier).map_or(64, |id| items.max_stack_size(id));
        let actions = vec![
            ItemStackRequestActionType::CraftCreative {
                creative_item_network_id: self.creative_network_id(identifier),
                number_of_requested_crafts: 1,
            },
            ItemStackRequestActionType::Place {
                amount: stack as i8,
                source: slot(ContainerEnumName::CreatedOutputContainer, CREATED_OUTPUT_SLOT, -1),
                destination: slot(ContainerEnumName::HotbarContainer, hotbar, 0),
            },
        ];
        self.send(BedrockProtocol::ItemStackRequestPacket(
            ItemStackRequestPacket {
                requests: vec![RequestsEntry {
                    client_request_id: self.request_id,
                    actions,
                    strings_to_filter: Vec::new(),
                    strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
                }],
            }
            .into(),
        ));
    }

    fn held(&self, slot: i8) -> ItemStack {
        self.app
            .world()
            .get::<PlayerInventory>(self.app.session)
            .and_then(|inventory| inventory.main().get(slot as usize).cloned())
            .unwrap_or_else(ItemStack::air)
    }

    fn select(&mut self, slot: i8) {
        let item = self.held(slot).to_descriptor(None);
        self.send(BedrockProtocol::MobEquipmentPacket(
            MobEquipmentPacket {
                target_runtime_id: self.runtime_id(),
                item,
                slot,
                selected_slot: slot,
                container_id: ContainerID::INVENTORY,
            }
            .into(),
        ));
    }

    fn click(&mut self, position: IVec3, face: i32, slot: i8) {
        self.use_item(ItemUseInventoryTransactionType::Place, position, face, slot);
    }

    fn click_air(&mut self, slot: i8) {
        self.use_item(ItemUseInventoryTransactionType::Use, IVec3::ZERO, NO_FACE, slot);
    }

    fn use_item(&mut self, action: ItemUseInventoryTransactionType, position: IVec3, face: i32, slot: i8) {
        let eye = self.position + Vec3::Y * EYE_HEIGHT;
        let held_item = self.held(slot).to_descriptor(None);
        let block_runtime_id = crate::level::levels::dimension(self.app.world(), DimensionId(0))
            .and_then(|dimension| dimension.get_block(position.into(), 0))
            .map_or(0, |block| block.raw() as u32);
        self.send(BedrockProtocol::InventoryTransactionPacket(
            InventoryTransactionPacket {
                legacy_request_id: 0,
                legacy_set_item_slots: None,
                actions: vec![],
                data: InventoryTransactionData::ItemUse(bedrock::protocol::v2193::types::ItemUseTransactionData {
                    action_type: action as i32,
                    trigger_type: 0,
                    block_position: NetworkBlockPosition {
                        x: position.x,
                        y: position.y,
                        z: position.z,
                    },
                    block_face: face as u8,
                    hotbar_slot: slot as i32,
                    hand: 0,
                    held_item,
                    player_position: (eye.x, eye.y, eye.z),
                    click_position: (0.5, 1.0, 0.5),
                    block_runtime_id,
                    client_prediction: 0,
                    client_cooldown_state: 0,
                }),
            }
            .into(),
        ));
    }

    fn close(&mut self, container_id: ContainerID) {
        self.send(BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id,
                container_type: ContainerType::Container,
                server_initiated_close: false,
            }
            .into(),
        ));
    }

    fn respawn(&mut self) {
        self.send(BedrockProtocol::RespawnPacket(
            RespawnPacket {
                position: (0.0, 0.0, 0.0),
                state: PlayerRespawnState::ClientReadyToSpawn,
                player_runtime_id: self.runtime_id(),
            }
            .into(),
        ));
        self.action(PlayerActionType::Respawn, IVec3::ZERO, -1);
    }
}

fn join(mut app: TestApp) -> Client {
    app.tick();
    app.receive(BedrockProtocol::ResourcePackClientResponsePacket(ResourcePackClientResponsePacket::DownloadingFinished.into()));
    app.tick();
    app.receive(BedrockProtocol::ResourcePackClientResponsePacket(ResourcePackClientResponsePacket::ResourcePackStackFinished.into()));
    app.ticks(2);
    assert!(app.is_player(), "the session has no player after the resource stack");
    app.receive(BedrockProtocol::RequestChunkRadiusPacket(RequestChunkRadiusPacket { chunk_radius: 8, max_chunk_radius: 8 }.into()));
    app.ticks(2);
    assert_eq!(app.session_state(), Some(SessionState::Play));
    let actor = app.actor().expect("the player has an actor id");
    app.receive(BedrockProtocol::SetLocalPlayerAsInitializedPacket(
        SetLocalPlayerAsInitializedPacket {
            player_id: ActorRuntimeID(actor.runtime_id),
        }
        .into(),
    ));
    app.ticks(5);
    let spawn = levels::default_level(app.world()).spawn;
    Client {
        app,
        runtime_id: actor.runtime_id,
        position: Vec3::new(spawn.x as f32 + 0.5, spawn.y as f32, spawn.z as f32 + 0.5),
        client_tick: 0,
        request_id: -1,
    }
}

fn container_opened(app: &TestApp, since: u64) -> Option<ContainerID> {
    app.sent_since(since).find_map(|packet| match packet {
        BedrockProtocol::ContainerOpenPacket(open) => Some(open.container_id),
        _ => None,
    })
}

fn run_session(app: TestApp) -> TestApp {
    let mut client = join(app);
    let floor = FLOOR_HEIGHT as i32 - 1;

    client.chat(CHAT);
    client.step(3);

    client.command("/gamemode creative");
    client.step(3);

    for _ in 0..WALK_STEPS {
        client.input(Vec3::X * WALK_STEP);
        client.step(1);
    }
    client.input(Vec3::ZERO);
    client.step(2);

    client.action(PlayerActionType::CreativeDestroyBlock, IVec3::new(5, floor, 0), UP);
    client.step(3);

    client.take_creative("minecraft:stone", 0);
    client.step(2);
    client.take_creative("minecraft:chest", 1);
    client.step(2);

    client.select(0);
    client.step(1);
    client.click(IVec3::new(4, floor, 2), UP, 0);
    client.step(3);

    client.select(1);
    client.step(1);
    client.click(IVec3::new(4, floor, -2), UP, 1);
    client.step(3);

    let opened_from = client.app.tick + 1;
    client.click(IVec3::new(4, floor + 1, -2), UP, 1);
    client.step(3);
    if let Some(container) = container_opened(&client.app, opened_from) {
        client.close(container);
        client.step(3);
    }

    client.command("/kill @s");
    client.step(5);
    client.respawn();
    client.step(5);

    client.app
}

fn replace_number(text: &str, number: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(number) {
        let before = rest[..index].chars().next_back();
        let after = rest[index + number.len()..].chars().next();
        let standalone = !before.is_some_and(|c| c.is_ascii_digit() || c == '-') && !after.is_some_and(|c| c.is_ascii_digit());
        out.push_str(&rest[..index]);
        out.push_str(if standalone { with } else { number });
        rest = &rest[index + number.len()..];
    }
    out.push_str(rest);
    out
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn sorted(map: &HashMap<String, nbtx::Value>) -> BTreeMap<&String, &nbtx::Value> {
    map.iter().collect()
}

fn ordered_debug(packet: &BedrockProtocol) -> String {
    match packet {
        BedrockProtocol::StartGamePacket(start) => {
            let mut rest = start.clone();
            let blocks = std::mem::take(&mut rest.block_properties);
            let properties = std::mem::take(&mut rest.player_property_data);
            let blocks: Vec<_> = blocks.iter().map(|block| (&block.block_name, sorted(&block.block_definition))).collect();
            format!("StartGamePacket({rest:?}, block_properties: {blocks:?}, player_property_data: {:?})", sorted(&properties))
        }
        other => format!("{other:?}"),
    }
}

fn normalise(packet: &BedrockProtocol, unique_id: i64) -> String {
    let debug = replace_number(&ordered_debug(packet), &unique_id.to_string(), "<unique-id>");
    if debug.len() <= SUMMARY_LENGTH {
        return debug;
    }
    let name = debug.split(['(', ' ', '{']).next().unwrap_or_default();
    format!("{name} len={} fnv={:016x}", debug.len(), fnv(&debug))
}

fn capture(sent: &[Sent], unique_id: i64) -> String {
    let mut out = String::new();
    for sent in sent {
        writeln!(out, "tick {} | {}", sent.tick, normalise(&sent.packet, unique_id)).unwrap();
    }
    out
}

fn chat_echo(packet: &BedrockProtocol) -> bool {
    matches!(packet, BedrockProtocol::TextPacket(text) if matches!(&text.message_type, TextPacketType::Chat { message, .. } if message == CHAT))
}

#[test]
fn a_rod_click_whose_start_using_flag_arrives_a_tick_later_toggles_the_hook_once() {
    let mut client = join(TestApp::new());
    client.command("/gamemode creative");
    client.step(3);
    client.take_creative("minecraft:fishing_rod", 0);
    client.step(2);
    client.select(0);
    client.step(1);
    let hook = |client: &Client| client.app.world().get::<ActiveHook>(client.app.session).map(|active| active.0);

    client.click_air(0);
    client.step(1);
    let cast = hook(&client);
    assert!(cast.is_some(), "the click casts a hook");
    client.input_started_using();
    client.step(1);
    assert_eq!(hook(&client), cast, "the flag leaves the hook out");

    client.click_air(0);
    client.step(1);
    assert_eq!(hook(&client), None, "the second click pulls the hook in");
    client.input_started_using();
    client.step(1);
    assert_eq!(hook(&client), None, "the flag does not cast again");
}

#[test]
fn a_scripted_session_sends_the_expected_packets() {
    let app = run_session(TestApp::new());
    let unique_id = app.actor().expect("the player has an actor id").unique_id;
    let packets: Vec<&BedrockProtocol> = app.sent.iter().map(|sent| &sent.packet).collect();
    let has = |test: fn(&BedrockProtocol) -> bool| packets.iter().any(|packet| test(packet));

    assert_eq!(app.session_state(), Some(SessionState::Play));
    assert!(has(|packet| matches!(packet, BedrockProtocol::StartGamePacket(_))), "no StartGame");
    assert!(has(|packet| matches!(packet, BedrockProtocol::LevelChunkPacket(_))), "no chunks");
    assert!(has(chat_echo), "no chat echo");
    assert!(has(|packet| matches!(packet, BedrockProtocol::DeathInfoPacket(_))), "no death");
    assert!(
        has(|packet| matches!(packet, BedrockProtocol::RespawnPacket(respawn) if matches!(respawn.state, PlayerRespawnState::ReadyToSpawn))),
        "no respawn"
    );

    if let Some(path) = std::env::var_os("CHORUS_CAPTURE") {
        std::fs::write(path, capture(&app.sent, unique_id)).expect("the capture is written");
    }
}

#[test]
fn the_scripted_session_runs_under_server_plugins_alone() {
    let mut client = join(TestApp::server_only());
    let floor = FLOOR_HEIGHT as i32 - 1;
    client.chat(CHAT);
    client.step(3);
    client.command("/gamemode creative");
    client.step(3);
    for _ in 0..WALK_STEPS {
        client.input(Vec3::X * WALK_STEP);
        client.step(1);
    }
    client.input(Vec3::ZERO);
    client.step(2);
    client.action(PlayerActionType::CreativeDestroyBlock, IVec3::new(5, floor, 0), UP);
    client.step(3);
    client.command("/kill @s");
    client.step(5);
    client.respawn();
    client.step(5);
    assert_eq!(client.app.session_state(), Some(SessionState::Play));
    let kinds = client.app.world().resource::<crate::actor::kind::ActorRegistry>();
    assert_eq!(kinds.client("minecraft:item").and_then(|actor| actor.numeric_id), Some(64));
    assert_eq!(kinds.client("minecraft:xp_orb").and_then(|actor| actor.numeric_id), Some(69));
}

fn told_to_spawn(packet: &BedrockProtocol) -> bool {
    matches!(packet, BedrockProtocol::PlayStatusPacket(packet) if matches!(packet.status, PlayStatus::PlayerSpawn))
}

macro_rules! session_without {
    ($($name:ident: $plugin:ty),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                let app = run_session(TestApp::without::<$plugin>());
                assert_eq!(app.session_state(), Some(SessionState::Play));
                assert!(app.sent.iter().any(|sent| told_to_spawn(&sent.packet)), "the client is never told to spawn");
            }
        )*
    };
}

session_without! {
    the_session_runs_without_bed: crate::world::bed::BedPlugin,
    the_session_runs_without_door: crate::world::door::DoorPlugin,
    the_session_runs_without_bucket: crate::world::bucket::BucketPlugin,
    the_session_runs_without_workbench: crate::world::workbench::WorkbenchPlugin,
    the_session_runs_without_furnace: crate::world::furnace::FurnacePlugin,
    the_session_runs_without_brewing: crate::world::brewing::BrewingPlugin,
    the_session_runs_without_enchanting: crate::world::enchanting::EnchantingPlugin,
    the_session_runs_without_anvil: crate::world::anvil::AnvilPlugin,
    the_session_runs_without_tnt: crate::world::tnt::TntPlugin,
    the_session_runs_without_cake: crate::world::cake::CakePlugin,
    the_session_runs_without_jukebox: crate::world::jukebox::JukeboxPlugin,
    the_session_runs_without_locator_bar: crate::world::locator::VanillaLocatorBarPlugin,
    the_session_runs_without_scaffolding: crate::world::scaffolding::ScaffoldingPlugin,
    the_session_runs_without_structure: crate::world::structure::StructurePlugin,
    the_session_runs_without_fishing: crate::actor::fishing::FishingPlugin,
    the_session_runs_without_trident: crate::player::trident::TridentPlugin,
    the_session_runs_without_firework: crate::actor::firework::FireworkPlugin,
    the_session_runs_without_mob_spawning: crate::actor::spawning::MobSpawningPlugin,
    the_session_runs_without_fall: crate::player::fall::FallPlugin,
    the_session_runs_without_combat: crate::player::combat::CombatPlugin,
    the_session_runs_without_hunger: crate::player::hunger::HungerPlugin,
    the_session_runs_without_food: crate::player::food::FoodPlugin,
    the_session_runs_without_potion: crate::player::potion::PotionPlugin,
    the_session_runs_without_armor: crate::player::wear::ArmorPlugin,
    the_session_runs_without_shield: crate::player::shield::ShieldPlugin,
    the_session_runs_without_totem: crate::player::totem::TotemPlugin,
    the_session_runs_without_mace: crate::player::smash::MacePlugin,
    the_session_runs_without_crossbow: crate::player::crossbow::CrossbowPlugin,
    the_session_runs_without_brush: crate::player::brush::BrushPlugin,
    the_session_runs_without_redstone: crate::redstone::RedstonePlugin,
}

mod explosions;

mod teleport;

mod flight;

mod beds;

mod attacks;

mod mining;

mod offhand;

mod totem;

mod cake;

mod states;
