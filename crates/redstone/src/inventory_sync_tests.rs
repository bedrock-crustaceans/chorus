use crate::block_edit::{BlockAction, BlockActionRequest};
use crate::item::item_stack::ItemStack;
use crate::network::session::Session;
use crate::placement_tests::{Harness, TARGET, UP, harness};
use crate::protocol::BedrockProtocol;
use crate::protocol::PacketReceived;
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::enums::TextProcessingEventOrigin;
use bedrock::protocol::v662::packets::ItemStackRequestPacket;
use bedrock::protocol::v662::packets::RequestsEntry;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v2168::enums::ItemStackNetResult;
use bedrock::protocol::v2168::types::ItemStackRequestSlotInfo;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ItemStackRequestActionType;
use bevy_ecs::message::Messages;
use bevy_ecs::system::RunSystemOnce;
use chorus_game::inventory::net::{decode_inventory_requests, send_inventory_results};
use chorus_game::inventory::systems::handle_inventory_requests;
use chorus_game::inventory::{InventoryActivity, InventoryRequested, InventoryResolved, PlayerInventory};
use glam::{IVec3, Vec3};

type Action = ItemStackRequestActionType<BedrockProtocol>;
type SlotInfo = ItemStackRequestSlotInfo<BedrockProtocol>;

const CREATED_OUTPUT_SLOT: i8 = 50;

fn info(container: ContainerEnumName, slot: i8, raw_id: i32) -> SlotInfo {
    ItemStackRequestSlotInfo {
        container_name: FullContainerName { container, dynamic_id: None },
        slot,
        raw_id,
    }
}

fn hotbar(slot: i8, raw_id: i32) -> SlotInfo {
    info(ContainerEnumName::HotbarContainer, slot, raw_id)
}

fn created_output() -> SlotInfo {
    info(ContainerEnumName::CreatedOutputContainer, CREATED_OUTPUT_SLOT, -1)
}

fn cursor(raw_id: i32) -> SlotInfo {
    info(ContainerEnumName::CursorContainer, 0, raw_id)
}

impl Harness {
    fn item(&self, identifier: &str, count: u16) -> ItemStack {
        let mut stack = self.creative_stack(identifier);
        stack.count = count;
        stack
    }

    fn creative_network_id(&self, identifier: &str) -> u32 {
        let items = self.world.resource::<ItemRegistry>();
        let id = items.get(identifier).unwrap();
        items
            .to_creative_packet()
            .contents
            .iter()
            .find(|content| content.item_instance.id as i16 == id && content.item_instance.aux_value == 0)
            .map(|content| content.creative_net_id)
            .unwrap_or_else(|| panic!("{identifier} is not in the creative list"))
    }

    fn inventory(&self) -> &PlayerInventory {
        self.world.get::<PlayerInventory>(self.player).unwrap()
    }

    fn stack_id(&self, slot: usize) -> i32 {
        self.inventory().main().stack_id(slot)
    }

    fn give(&mut self, slot: usize, stack: ItemStack) {
        self.world.get_mut::<PlayerInventory>(self.player).unwrap().main_mut().set(slot, stack);
    }

    fn name_of(&self, stack: &ItemStack) -> Option<String> {
        (!stack.is_empty()).then(|| self.world.resource::<ItemRegistry>().identifier(stack.id).unwrap().to_string())
    }

    fn held_identifier(&self) -> Option<String> {
        self.name_of(self.inventory().held_item())
    }

    fn slot_identifier(&self, slot: usize) -> Option<String> {
        self.name_of(self.inventory().main().get(slot).unwrap())
    }

    fn cursor_identifier(&self) -> Option<String> {
        self.name_of(self.inventory().ui().get(chorus_game::inventory::UI_CURSOR).unwrap())
    }

    fn deliver(&mut self, packet: BedrockProtocol) -> Vec<BedrockProtocol> {
        let entity = self.player;
        match packet {
            BedrockProtocol::ItemStackRequestPacket(packet) => {
                self.world.write_message(PacketReceived { entity, sequence: 0, packet: *packet });
            }
            BedrockProtocol::MobEquipmentPacket(packet) => {
                self.world.write_message(PacketReceived { entity, sequence: 0, packet: *packet });
            }
            other => panic!("the harness does not deliver {other:?}"),
        }
        self.world.run_system_once(decode_inventory_requests).unwrap();
        self.world.resource_mut::<Messages<PacketReceived<ItemStackRequestPacket<BedrockProtocol>>>>().clear();
        self.world.resource_mut::<Messages<PacketReceived<MobEquipmentPacket<BedrockProtocol>>>>().clear();
        self.world.run_system_once(handle_inventory_requests).unwrap();
        self.world.resource_mut::<Messages<InventoryRequested>>().clear();
        self.world.run_system_once(send_inventory_results).unwrap();
        self.world.resource_mut::<Messages<InventoryResolved>>().clear();
        self.world.resource_mut::<Messages<InventoryActivity>>().clear();

        let mut session = self.world.get_mut::<Session>(self.player).unwrap();
        let batches = session.take_outgoing();
        batches.into_iter().flat_map(|batch| session.decode(batch.data, usize::MAX)).collect()
    }

    fn request(&mut self, actions: Vec<Action>) -> Vec<BedrockProtocol> {
        let entry = RequestsEntry {
            client_request_id: -2,
            actions,
            strings_to_filter: Vec::new(),
            strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
        };
        self.deliver(BedrockProtocol::ItemStackRequestPacket(ItemStackRequestPacket { requests: vec![entry] }.into()))
    }

    fn select(&mut self, slot: i8) -> Vec<BedrockProtocol> {
        let item = self.inventory().main().get(slot as usize).cloned().unwrap_or_else(ItemStack::air);
        self.deliver(BedrockProtocol::MobEquipmentPacket(
            MobEquipmentPacket {
                target_runtime_id: ActorRuntimeID(1),
                item: item.to_descriptor(None),
                slot,
                selected_slot: slot,
                container_id: ContainerID::INVENTORY,
            }
            .into(),
        ))
    }

    fn place_from(&mut self, slot: u8) -> String {
        self.world.resource_mut::<Messages<BlockActionRequest>>().write(BlockActionRequest {
            entity: self.player,
            action: BlockAction::Place,
            position: TARGET,
            face: UP,
            slot: Some(slot),
            predicted: true,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        });
        self.world.run_system_once(crate::block_edit::handle_block_actions).unwrap();
        self.world.flush();
        self.world.resource_mut::<Messages<BlockActionRequest>>().clear();
        self.identifier_at(TARGET + IVec3::Y)
    }

    fn craft_redstone(&self) -> Action {
        Action::CraftCreative {
            creative_item_network_id: self.creative_network_id("minecraft:redstone"),
            number_of_requested_crafts: 1,
        }
    }
}

fn place_created(destination: SlotInfo) -> Action {
    Action::Place {
        amount: 64,
        source: created_output(),
        destination,
    }
}

fn results(packets: &[BedrockProtocol]) -> Vec<ItemStackNetResult> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            BedrockProtocol::ItemStackResponsePacket(response) => Some(response.responses.iter().map(|info| info.result.clone()).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn assert_success(packets: &[BedrockProtocol]) {
    let results = results(packets);
    assert!(
        !results.is_empty() && results.iter().all(|result| matches!(result, ItemStackNetResult::Success)),
        "expected success, got {results:?}"
    );
}

fn resent_inventory(packets: &[BedrockProtocol]) -> bool {
    packets.iter().any(|packet| matches!(packet, BedrockProtocol::InventoryContentPacket(_)))
}

#[test]
fn a_creative_item_dragged_onto_an_empty_slot_is_held_and_placed() {
    let mut harness = harness();
    let out = harness.request(vec![harness.craft_redstone(), place_created(hotbar(0, 0))]);

    assert_success(&out);
    assert_eq!(harness.held_identifier().as_deref(), Some("minecraft:redstone"));
    assert_eq!(harness.place_from(0), "minecraft:redstone_wire");
}

#[test]
fn a_creative_item_dragged_onto_an_occupied_slot_replaces_it() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let occupied = harness.stack_id(0);
    let out = harness.request(vec![harness.craft_redstone(), place_created(hotbar(0, occupied))]);

    assert_success(&out);
    assert_eq!(harness.held_identifier().as_deref(), Some("minecraft:redstone"));
    assert_eq!(harness.place_from(0), "minecraft:redstone_wire");
}

#[test]
fn destroying_the_old_stack_before_creating_replaces_it() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let occupied = harness.stack_id(0);
    let out = harness.request(vec![
        Action::Destroy {
            amount: 1,
            source: hotbar(0, occupied),
        },
        harness.craft_redstone(),
        place_created(hotbar(0, 0)),
    ]);

    assert_success(&out);
    assert_eq!(harness.held_identifier().as_deref(), Some("minecraft:redstone"));
    assert_eq!(harness.place_from(0), "minecraft:redstone_wire");
}

#[test]
fn creating_into_the_cursor_and_swapping_replaces_the_slot() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let occupied = harness.stack_id(0);
    let out = harness.request(vec![
        harness.craft_redstone(),
        Action::Take {
            amount: 64,
            source: created_output(),
            destination: cursor(0),
        },
        Action::Swap {
            source: cursor(-1),
            destination: hotbar(0, occupied),
        },
    ]);

    assert_success(&out);
    assert_eq!(harness.held_identifier().as_deref(), Some("minecraft:redstone"));
    assert_eq!(harness.cursor_identifier().as_deref(), Some("minecraft:grass_block"));
}

#[test]
fn dragging_a_hotbar_item_to_the_creative_panel_empties_the_slot() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 64);
    harness.give(0, grass);
    let occupied = harness.stack_id(0);
    let out = harness.request(vec![Action::Destroy {
        amount: 64,
        source: hotbar(0, occupied),
    }]);

    assert_success(&out);
    assert_eq!(harness.held_identifier(), None);
    assert_eq!(harness.place_from(0), "minecraft:air");
}

#[test]
fn a_rejected_request_is_answered_with_an_error_only_and_leaves_the_inventory_unchanged() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let out = harness.request(vec![Action::Destroy {
        amount: 1,
        source: hotbar(0, 999_999),
    }]);

    assert!(matches!(results(&out).as_slice(), [ItemStackNetResult::Error]));
    assert!(!resent_inventory(&out));
    assert_eq!(harness.held_identifier().as_deref(), Some("minecraft:grass_block"));
}

#[test]
fn an_unconvertible_request_is_answered_with_an_error_only() {
    let mut harness = harness();
    let out = harness.request(vec![Action::CraftLoom {
        pattern_id: String::new(),
        number_of_requested_crafts: 1,
    }]);

    assert!(matches!(results(&out).as_slice(), [ItemStackNetResult::Error]));
    assert!(!resent_inventory(&out));
}

#[test]
fn selecting_a_slot_then_placing_uses_the_selected_stack() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    let redstone = harness.item("minecraft:redstone", 1);
    harness.give(0, grass);
    harness.give(3, redstone);
    harness.select(3);

    assert_eq!(harness.inventory().held_slot(), 3);
    assert_eq!(harness.place_from(3), "minecraft:redstone_wire");
}

#[test]
fn filling_a_slot_then_selecting_it_agrees_with_the_server() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let out = harness.request(vec![harness.craft_redstone(), place_created(hotbar(2, 0))]);
    assert_success(&out);
    let out = harness.select(2);

    assert!(!out.iter().any(|packet| matches!(packet, BedrockProtocol::MobEquipmentPacket(_))));
    assert_eq!(harness.slot_identifier(2).as_deref(), Some("minecraft:redstone"));
    assert_eq!(harness.place_from(2), "minecraft:redstone_wire");
}

#[test]
fn a_request_from_a_dead_player_is_answered_with_an_error_only() {
    let mut harness = harness();
    let grass = harness.item("minecraft:grass_block", 1);
    harness.give(0, grass);
    let occupied = harness.stack_id(0);
    harness.world.entity_mut(harness.player).insert(chorus_game::player::health::Dead);
    let out = harness.request(vec![Action::Destroy {
        amount: 1,
        source: hotbar(0, occupied),
    }]);

    let results = results(&out);
    assert!(matches!(results.as_slice(), [ItemStackNetResult::Error]), "expected one error, got {results:?}");
    assert!(!resent_inventory(&out));
    assert_eq!(harness.slot_identifier(0).as_deref(), Some("minecraft:grass_block"));
}
