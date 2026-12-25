use crate::inventory::net::{error_response, slot_info};
use crate::inventory::stack_request::{Container, SlotAddress};
use crate::inventory::{HOTBAR_SIZE, PlayerInventory};
use crate::item::item_stack::ItemStack;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::{BedrockProtocol, PacketReceived};
use bedrock::protocol::v662::packets::ItemStackResponsePacket;
use bedrock::protocol::v712::types::ItemStackResponseContainerInfo;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v2168::enums::ItemStackNetResult;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bedrock::protocol::v2193::types::ItemStackResponseInfo;
use bedrock::protocol::v2259::enums::{ContainerEnumName, ItemStackRequestActionType};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Query, ResMut, Resource};
use tracing::debug;

struct MinedWith {
    slot: usize,
    item: ItemStack,
}

struct MineRequest {
    entity: Entity,
    client_request_id: i32,
    tool: Option<MinedWith>,
}

/// Requests from player input to wear the mining tool. The client shows its own prediction of the slot until each one is answered.
#[derive(Resource, Default)]
pub struct MineRequests(Vec<MineRequest>);

impl MineRequests {
    fn follows(&self, entity: Entity, request_id: i32, slot: usize) -> bool {
        self.0
            .iter()
            .any(|known| known.entity == entity && known.client_request_id == request_id && known.tool.as_ref().is_some_and(|tool| tool.slot == slot))
    }
}

fn hotbar_address(slot: usize) -> SlotAddress {
    SlotAddress::new(Container::Main, slot)
}

pub fn decode_mine_requests(
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    mut requests: ResMut<MineRequests>,
    mut players: Query<(&Session, &mut PlayerInventory)>,
) {
    for input in inputs.read() {
        let Some(request) = &input.packet.item_stack_request else { continue };
        let Ok((session, mut inventory)) = players.get_mut(input.entity) else { continue };
        let mined = match request.actions.as_slice() {
            [ItemStackRequestActionType::ScreenHUDMineBlock { hotbar_slot, stack_network_id, .. }] => {
                usize::try_from(*hotbar_slot).ok().filter(|slot| *slot < HOTBAR_SIZE).map(|slot| (slot, *stack_network_id))
            }
            _ => None,
        };
        let tool = mined.filter(|_| session.get_state() == SessionState::Play).and_then(|(slot, stack_id)| {
            let current = inventory.main().stack_id(slot);
            let matches = if stack_id < 0 {
                requests.follows(input.entity, stack_id, slot) || inventory.requested_stack_id(stack_id, hotbar_address(slot)) == Some(current)
            } else {
                stack_id == current
            };
            let item = inventory.main().get(slot).filter(|item| matches && !item.is_empty()).cloned();
            if item.is_none() {
                inventory.bypass_change_detection().main_mut().resend(slot);
            }
            item.map(|item| MinedWith { slot, item })
        });
        requests.0.push(MineRequest {
            entity: input.entity,
            client_request_id: request.client_request_id,
            tool,
        });
    }
}

pub fn answer_mine_requests(mut requests: ResMut<MineRequests>, mut players: Query<(&mut Session, &mut PlayerInventory)>) {
    for request in requests.0.drain(..) {
        let Ok((mut session, mut inventory)) = players.get_mut(request.entity) else { continue };
        let kept = request.tool.filter(|tool| inventory.main().get(tool.slot).is_some_and(|now| is_same_tool(&tool.item, now)));
        debug!(
            "mine request answered: player={:?} id={} slot={:?}",
            request.entity,
            request.client_request_id,
            kept.as_ref().map(|tool| tool.slot)
        );
        let response = match kept {
            Some(tool) => {
                let stack_id = inventory.main().stack_id(tool.slot);
                inventory.bypass_change_detection().remember_request(request.client_request_id, [(hotbar_address(tool.slot), stack_id)]);
                worn_response(request.client_request_id, tool.slot, &inventory)
            }
            None => error_response(request.client_request_id),
        };
        session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses: vec![response] }.into()));
    }
}

fn is_same_tool(before: &ItemStack, now: &ItemStack) -> bool {
    let mut before = before.clone();
    before.edit_data(|data| data.damage = now.damage());
    !now.is_empty() && before.count == now.count && before.is_same(now)
}

fn worn_response(client_request_id: i32, slot: usize, inventory: &PlayerInventory) -> ItemStackResponseInfo<BedrockProtocol> {
    let main = inventory.main();
    ItemStackResponseInfo {
        result: ItemStackNetResult::Success,
        client_request_id,
        containers: Some(vec![ItemStackResponseContainerInfo {
            container_name: FullContainerName {
                container: ContainerEnumName::HotbarContainer,
                dynamic_id: None,
            },
            slots: main.get(slot).map(|stack| slot_info(slot as i8, stack, main.stack_id(slot))).into_iter().collect(),
        }]),
    }
}
