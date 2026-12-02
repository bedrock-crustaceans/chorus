use crate::item::item_data::enchantment;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::player::using::{ItemInUse, ItemUseRules, UseDuration, UseRequirement, UseRule};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v2168::enums::PlayerAuthInputData;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res, ResMut};

const CLICK_AIR: i32 = 1;
const RELEASE: i32 = 0;
const HELD_UNTIL_RELEASED: UseDuration = UseDuration::UntilReleased;
const CROSSBOW_CHARGE: UseDuration = UseDuration::Enchanted {
    base: 25,
    per_level: 5,
    enchantment: enchantment::QUICK_CHARGE,
};
const CHARGED_ITEM_KEY: &str = "chargedItem";

pub fn register_use_rules(items: Res<ItemRegistry>, mut rules: ResMut<ItemUseRules>) {
    let ids = |names: &[&str]| names.iter().filter_map(|name| items.get(name)).collect::<Vec<_>>();
    let arrows = ids(&["minecraft:arrow"]);
    let crossbow_ammo = ids(&["minecraft:arrow", "minecraft:firework_rocket"]);
    let table = [
        ("minecraft:bow", UseRequirement::Ammo(arrows), HELD_UNTIL_RELEASED),
        (
            "minecraft:crossbow",
            UseRequirement::UnchargedWithAmmo {
                ammo: crossbow_ammo,
                charge_key: CHARGED_ITEM_KEY,
            },
            CROSSBOW_CHARGE,
        ),
        ("minecraft:trident", UseRequirement::Undamaged, HELD_UNTIL_RELEASED),
        ("minecraft:spyglass", UseRequirement::Always, HELD_UNTIL_RELEASED),
        ("minecraft:goat_horn", UseRequirement::Always, UseDuration::Ticks(20)),
        ("minecraft:milk_bucket", UseRequirement::Always, UseDuration::Ticks(32)),
    ];
    for (name, requirement, duration) in table {
        if let Some(id) = items.get(name) {
            rules.0.insert(id, UseRule { requirement, duration });
        }
    }
}

fn decoded_kind(packet: &BedrockProtocol) -> Option<ItemUseKind> {
    match packet {
        BedrockProtocol::InventoryTransactionPacket(packet) => match &packet.data {
            InventoryTransactionData::ItemUse(data) if data.action_type == CLICK_AIR => Some(ItemUseKind::Start),
            InventoryTransactionData::ItemRelease(data) if data.action_type == RELEASE => Some(ItemUseKind::Release),
            _ => None,
        },
        BedrockProtocol::PlayerAuthInputPacket(packet) => {
            let flagged = packet.input_data.contains(&PlayerAuthInputData::StartUsingItem);
            let clicked = packet.item_use_transaction.as_ref().is_some_and(|transaction| transaction.item_use.action_type == CLICK_AIR);
            (flagged || clicked).then_some(ItemUseKind::Start)
        }
        _ => None,
    }
}

pub fn decode_item_use(mut packet_reader: MessageReader<PacketReceivedMessage>, players: Query<(&PlayerInventory, &ItemInUse)>, server: Res<ServerState>, mut writer: MessageWriter<ItemUseMessage>) {
    let now = server.tick();
    for ev in packet_reader.read() {
        let Some(kind) = decoded_kind(&ev.packet) else { continue };
        let Ok((inventory, using)) = players.get(ev.entity) else { continue };
        let (item, slot) = (inventory.held_item().id, inventory.held_slot());
        writer.write(match kind {
            ItemUseKind::Start => ItemUseMessage::start(ev.entity, item, slot),
            ItemUseKind::Release => ItemUseMessage::release(ev.entity, item, slot, using.held_ticks(item, slot, now)),
        });
    }
}
