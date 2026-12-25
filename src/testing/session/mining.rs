use super::*;
use crate::player::wear::ItemWearAttempt;
use bedrock::protocol::v662::enums::PlayerActionType as BlockActionType;
use bedrock::protocol::v662::types::BlockPos;
use bedrock::protocol::v2168::enums::ItemStackNetResult;
use bevy_ecs::prelude::On;

const PICKAXE: &str = "minecraft:golden_pickaxe";
const BLOCK: &str = "minecraft:netherrack";
const DIMENSION: DimensionId = DimensionId(0);

#[derive(Debug, PartialEq)]
enum Reply {
    Worn { id: i32, slot: i8, amount: i8, stack_id: Option<i32>, damage: i32 },
    Refused { id: i32 },
}

fn cell(index: i32) -> IVec3 {
    IVec3::new(1 + index, FLOOR_HEIGHT as i32 - 1, 0)
}

fn miner(damage: i32) -> Client {
    let mut client = join(TestApp::new());
    client.command("/gamemode survival");
    client.step(3);
    let world = client.app.app.world_mut();
    let block = world.resource::<crate::registry::block_registry::BlockRegistry>().get_block_id(BLOCK).expect("block");
    for index in 0..3 {
        assert!(levels::dimension_mut(world, DIMENSION).expect("dimension").set_block(cell(index).into(), 0, block));
    }
    set_tool(&mut client, damage);
    client.select(0);
    client.input(Vec3::ZERO);
    client.step(2);
    client
}

fn set_tool(client: &mut Client, damage: i32) {
    let session = client.app.session;
    let world = client.app.app.world_mut();
    let id = world.resource::<ItemRegistry>().get(PICKAXE).expect("pickaxe");
    let mut tool = ItemStack { id, count: 1, ..ItemStack::air() };
    tool.edit_data(|data| data.damage = damage);
    world.get_mut::<PlayerInventory>(session).expect("inventory").main_mut().set(0, tool);
}

fn stack_id(client: &Client) -> i32 {
    client.app.world().get::<PlayerInventory>(client.app.session).expect("inventory").main().stack_id(0)
}

fn wear_request(request_id: i32, stack_network_id: i32) -> InputStackRequest {
    InputStackRequest {
        client_request_id: request_id,
        actions: vec![ItemStackRequestActionType::ScreenHUDMineBlock {
            hotbar_slot: 0,
            predicted_durability: 1,
            stack_network_id,
        }],
        strings_to_filter: vec![],
        strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
    }
}

fn mine(client: &mut Client, target: IVec3, request_id: i32, stack_network_id: i32) {
    let actions = [BlockActionType::StartDestroyBlock, BlockActionType::PredictDestroyBlock]
        .into_iter()
        .map(|action_type| InputBlockAction {
            action_type,
            position: BlockPos {
                x: target.x,
                y: target.y,
                z: target.z,
            },
            facing: UP,
        })
        .collect();
    client.input_with(Vec3::ZERO, Some(wear_request(request_id, stack_network_id)), Some(actions));
}

fn is_mined(client: &Client, target: IVec3) -> bool {
    let block = levels::dimension(client.app.world(), DIMENSION).and_then(|dimension| dimension.get_block(target.into(), 0));
    block == Some(client.app.world().resource::<crate::registry::block_registry::BlockRegistry>().air())
}

fn replies(client: &Client, since: u64) -> Vec<Reply> {
    client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::ItemStackResponsePacket(packet) => Some(&packet.responses),
            _ => None,
        })
        .flatten()
        .map(|response| {
            let id = response.client_request_id;
            if !matches!(response.result, ItemStackNetResult::Success) {
                return Reply::Refused { id };
            }
            let containers = response.containers.as_ref().expect("containers");
            assert_eq!(containers.len(), 1);
            assert!(matches!(containers[0].container_name.container, ContainerEnumName::HotbarContainer));
            assert_eq!(containers[0].slots.len(), 1);
            let slot = &containers[0].slots[0];
            Reply::Worn {
                id,
                slot: slot.slot,
                amount: slot.amount,
                stack_id: slot.item_stack_net_id,
                damage: slot.durability_correction,
            }
        })
        .collect()
}

fn resends_before_reply(client: &Client, since: u64) -> usize {
    client
        .app
        .sent_since(since)
        .take_while(|packet| !matches!(packet, BedrockProtocol::ItemStackResponsePacket(_)))
        .filter(|packet| matches!(packet, BedrockProtocol::InventorySlotPacket(packet) if packet.container_id == ContainerID::INVENTORY.0 as u32 && packet.slot == 0))
        .count()
}

fn worn(client: &Client, id: i32, damage: i32) -> Reply {
    Reply::Worn {
        id,
        slot: 0,
        amount: 1,
        stack_id: Some(stack_id(client)),
        damage,
    }
}

#[test]
fn a_mined_block_answers_with_the_worn_tool() {
    let mut client = miner(4);
    let since = client.app.tick + 1;
    let held = stack_id(&client);
    mine(&mut client, cell(0), -3, held);
    client.step(3);
    assert!(is_mined(&client, cell(0)));
    assert_eq!(client.held(0).damage(), 5);
    assert_eq!(replies(&client, since), vec![worn(&client, -3, 5)]);
}

#[test]
fn a_tool_that_keeps_its_durability_answers_with_its_real_damage() {
    let mut client = miner(4);
    client.app.app.world_mut().add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
    let since = client.app.tick + 1;
    let held = stack_id(&client);
    mine(&mut client, cell(0), -3, held);
    client.step(3);
    assert!(is_mined(&client, cell(0)));
    assert_eq!(replies(&client, since), vec![worn(&client, -3, 4)]);
    assert_eq!(resends_before_reply(&client, since), 1);
}

#[test]
fn a_refused_break_still_answers_with_the_tool() {
    let mut client = miner(4);
    let since = client.app.tick + 1;
    let held = stack_id(&client);
    mine(&mut client, cell(0) + IVec3::X * 40, -3, held);
    client.step(3);
    assert_eq!(replies(&client, since), vec![worn(&client, -3, 4)]);
}

#[test]
fn a_tool_that_breaks_is_refused_after_its_empty_slot_is_sent() {
    let mut client = miner(0);
    let max = {
        let id = client.held(0).id;
        client.app.world().resource::<ItemRegistry>().max_durability(id).expect("durability")
    };
    set_tool(&mut client, max);
    client.step(2);
    let since = client.app.tick + 1;
    let held = stack_id(&client);
    mine(&mut client, cell(0), -3, held);
    client.step(3);
    assert!(client.held(0).is_empty());
    assert_eq!(replies(&client, since), vec![Reply::Refused { id: -3 }]);
    assert_eq!(resends_before_reply(&client, since), 1);
}

#[test]
fn an_unknown_stack_is_refused_after_the_slot_is_sent_again() {
    let mut client = miner(4);
    let since = client.app.tick + 1;
    let stale = stack_id(&client) + 1000;
    client.input_with(Vec3::ZERO, Some(wear_request(-3, stale)), None);
    client.step(3);
    assert_eq!(replies(&client, since), vec![Reply::Refused { id: -3 }]);
    assert_eq!(resends_before_reply(&client, since), 1);
}

#[test]
fn quick_breaks_may_refer_to_the_request_before_them() {
    let mut client = miner(4);
    let since = client.app.tick + 1;
    let held = stack_id(&client);
    mine(&mut client, cell(0), -3, held);
    mine(&mut client, cell(1), -5, -3);
    client.step(1);
    mine(&mut client, cell(2), -7, -5);
    client.step(3);
    let answered: Vec<i32> = replies(&client, since)
        .into_iter()
        .map(|reply| match reply {
            Reply::Worn { id, .. } => id,
            Reply::Refused { id } => panic!("request {id} was refused"),
        })
        .collect();
    assert_eq!(answered, vec![-3, -5, -7]);
    assert_eq!(replies(&client, since).pop(), Some(worn(&client, -7, client.held(0).damage())));
}
