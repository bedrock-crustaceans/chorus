use super::*;
use bedrock::protocol::v2168::enums::ItemStackNetResult;

const TOTEM: &str = "minecraft:totem_of_undying";
const OFFHAND_SLOT: i8 = 1;

fn holder() -> Client {
    let mut client = join(TestApp::new());
    client.command("/gamemode survival");
    client.step(3);
    let session = client.app.session;
    let world = client.app.app.world_mut();
    let id = world.resource::<ItemRegistry>().get(TOTEM).expect("totem");
    let totem = ItemStack { id, count: 1, ..ItemStack::air() };
    world.get_mut::<PlayerInventory>(session).expect("inventory").main_mut().set(0, totem);
    client.step(2);
    client
}

fn inventory(client: &Client) -> &PlayerInventory {
    client.app.world().get::<PlayerInventory>(client.app.session).expect("inventory")
}

fn slot(container: ContainerEnumName, slot: i8, raw_id: i32) -> ItemStackRequestSlotInfo<BedrockProtocol> {
    ItemStackRequestSlotInfo {
        container_name: FullContainerName { container, dynamic_id: None },
        slot,
        raw_id,
    }
}

fn request(client: &mut Client, action: ItemStackRequestActionType<BedrockProtocol>) -> bool {
    client.request_id -= 2;
    let since = client.app.tick + 1;
    client.send(BedrockProtocol::ItemStackRequestPacket(
        ItemStackRequestPacket {
            requests: vec![RequestsEntry {
                client_request_id: client.request_id,
                actions: vec![action],
                strings_to_filter: Vec::new(),
                strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
            }],
        }
        .into(),
    ));
    client.step(2);
    let answered: Vec<bool> = client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::ItemStackResponsePacket(packet) => Some(&packet.responses),
            _ => None,
        })
        .flatten()
        .filter(|response| response.client_request_id == client.request_id)
        .map(|response| matches!(response.result, ItemStackNetResult::Success))
        .collect();
    assert_eq!(answered.len(), 1);
    answered[0]
}

fn pick_up(client: &mut Client) {
    let source = slot(ContainerEnumName::HotbarContainer, 0, inventory(client).main().stack_id(0));
    let destination = slot(ContainerEnumName::CursorContainer, 0, 0);
    assert!(request(client, ItemStackRequestActionType::Take { amount: 1, source, destination }));
}

#[test]
fn a_totem_goes_into_the_offhand_and_back() {
    let mut client = holder();
    pick_up(&mut client);
    let source = slot(ContainerEnumName::CursorContainer, 0, inventory(&client).ui().stack_id(0));
    let destination = slot(ContainerEnumName::OffhandContainer, OFFHAND_SLOT, 0);
    assert!(request(&mut client, ItemStackRequestActionType::Place { amount: 1, source, destination }));
    assert_eq!(inventory(&client).offhand().get(0).map(|stack| stack.count), Some(1));

    let source = slot(ContainerEnumName::OffhandContainer, OFFHAND_SLOT, inventory(&client).offhand().stack_id(0));
    let destination = slot(ContainerEnumName::HotbarContainer, 3, 0);
    assert!(request(&mut client, ItemStackRequestActionType::Place { amount: 1, source, destination }));
    assert_eq!(client.held(3).count, 1);
}

#[test]
fn an_item_left_on_the_cursor_returns_to_the_inventory_on_close() {
    let mut client = holder();
    pick_up(&mut client);
    assert!(client.held(0).is_empty());
    client.close(ContainerID::FIRST);
    client.step(2);
    assert_eq!(client.held(0).count, 1);
    assert!(inventory(&client).ui().get(0).is_some_and(ItemStack::is_empty));
}
