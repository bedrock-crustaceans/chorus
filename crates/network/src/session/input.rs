use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v1001::types::InventoryAction;
use bedrock::protocol::v2259::enums::ItemStackRequestActionType;
use chorus_core::nbt;

fn item(data: &[u8]) -> bool {
    if data.len() > nbt::MAX_BYTES {
        return false;
    }
    match data.strip_prefix(&nbt::ITEM_HEADER) {
        Some(mut rest) => nbt::read_item_tag(&mut rest).is_some(),
        None => data.is_empty() || data.starts_with(&[0, 0]),
    }
}

fn inventory(actions: &[InventoryAction<BedrockProtocol>]) -> bool {
    actions
        .iter()
        .all(|action| item(&action.from_item_descriptor.user_data_buffer) && item(&action.to_item_descriptor.user_data_buffer))
}

#[allow(deprecated)]
fn stack(actions: &[ItemStackRequestActionType<BedrockProtocol>]) -> bool {
    actions.iter().all(|action| match action {
        ItemStackRequestActionType::CraftResults { result_items, .. } => result_items.iter().all(|result| item(&result.user_data_buffer)),
        _ => true,
    })
}

/// Cuts invalid items from player input so its movement survives, and returns whether to keep the packet.
pub(super) fn retain_valid(packet: &mut BedrockProtocol) -> bool {
    match packet {
        BedrockProtocol::BlockActorDataPacket(data) => nbt::valid_compound(data.actor_data_tags.iter().map(|(key, value)| (key.len(), value))),
        BedrockProtocol::MobEquipmentPacket(data) => item(&data.item.user_data_buffer),
        BedrockProtocol::InventoryTransactionPacket(data) => {
            inventory(&data.actions)
                && match &data.data {
                    InventoryTransactionData::ItemUse(data) => item(&data.held_item.user_data_buffer),
                    InventoryTransactionData::ItemUseOnEntity(data) => item(&data.held_item.user_data_buffer),
                    InventoryTransactionData::ItemRelease(data) => item(&data.held_item.user_data_buffer),
                    InventoryTransactionData::Normal | InventoryTransactionData::InventoryMismatch => true,
                }
        }
        BedrockProtocol::ItemStackRequestPacket(data) => data.requests.iter().all(|request| stack(&request.actions)),
        BedrockProtocol::PlayerAuthInputPacket(data) => {
            data.item_use_transaction.take_if(|tx| !inventory(&tx.actions.action) || !item(&tx.item_use.held_item.user_data_buffer));
            data.item_stack_request.take_if(|request| !stack(&request.actions));
            true
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_buffers_allow_empty_or_bounded_compounds() {
        assert!(item(&[]));
        assert!(item(&[0; 10]));
        assert!(item(&[255, 255, 1, 10, 0, 0, 0]));
        assert!(!item(&[255, 255, 1, 10, 0]));
        for len in [nbt::MAX_BYTES - 1, nbt::MAX_BYTES, nbt::MAX_BYTES + 1] {
            assert_eq!(item(&vec![0; len]), len <= nbt::MAX_BYTES);
        }
    }
}
