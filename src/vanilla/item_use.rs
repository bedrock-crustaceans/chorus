use crate::item::item_data::enchantment;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::player::item_use::{ItemUseKind, ItemUseMessage, ItemUseOnBlockMessage};
use crate::player::using::{EnchantedSound, ItemInUse, ItemUseRules, ProgressSound, UseAction, UseDuration, UseRequirement, UseRule};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use bedrock::protocol::v662::enums::ItemUseInventoryTransactionType;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v2168::enums::PlayerAuthInputData;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res, ResMut};
use glam::{IVec3, Vec3};

const CLICK_AIR: i32 = 1;
const RELEASE: i32 = 0;
const HELD_UNTIL_RELEASED: UseDuration = UseDuration::UntilReleased;
const CROSSBOW_CHARGE: UseDuration = UseDuration::Enchanted {
    base: 25,
    per_level: 5,
    enchantment: enchantment::QUICK_CHARGE,
};
const CHARGED_ITEM_KEY: &str = "chargedItem";
const SPYGLASS_USE_SOUND: &str = "item.spyglass.use";
const SPYGLASS_STOP_SOUND: &str = "item.spyglass.stop_using";
const GOAT_HORN_CALLS: [&str; 8] = ["horn_call0", "horn_call1", "horn_call2", "horn_call3", "horn_call4", "horn_call5", "horn_call6", "horn_call7"];
const GOAT_HORN_COOLDOWN_CATEGORY: &str = "goat_horn";
const GOAT_HORN_COOLDOWN_TICKS: u32 = 140;
const GOAT_HORN_USE_TICKS: u32 = 20;
const MILK_DRINK_TICKS: u32 = 32;
const EMPTY_BUCKET: &str = "minecraft:bucket";
const CROSSBOW_STAGES: [(u32, &str, &str); 3] = [
    (90, "crossbow.loading.start", "crossbow.quick_charge.start"),
    (50, "crossbow.loading.middle", "crossbow.quick_charge.middle"),
    (10, "crossbow.loading.end", "crossbow.quick_charge.end"),
];

fn crossbow_progress() -> impl Iterator<Item = ProgressSound> {
    CROSSBOW_STAGES.into_iter().map(|(remaining_percent, sound, quick_sound)| ProgressSound {
        remaining_percent,
        sound,
        enchanted: Some(EnchantedSound {
            enchantment: enchantment::QUICK_CHARGE,
            sound: quick_sound,
        }),
    })
}

pub fn register_use_rules(items: Res<ItemRegistry>, mut rules: ResMut<ItemUseRules>) {
    let ids = |names: &[&str]| names.iter().filter_map(|name| items.get(name)).collect::<Vec<_>>();
    let arrows = ids(&["minecraft:arrow"]);
    let crossbow_ammunition = ids(&["minecraft:arrow", "minecraft:firework_rocket"]);
    let table = [
        ("minecraft:bow", UseRule::new(UseRequirement::Ammo(arrows.clone()), HELD_UNTIL_RELEASED)),
        (
            "minecraft:crossbow",
            UseRule::new(
                UseRequirement::UnchargedWithAmmo {
                    ammo: crossbow_ammunition,
                    charge_key: CHARGED_ITEM_KEY,
                },
                CROSSBOW_CHARGE,
            )
            .with_progress(crossbow_progress()),
        ),
        (
            "minecraft:trident",
            UseRule::new(
                UseRequirement::All(vec![UseRequirement::Undamaged, UseRequirement::WetWhenEnchanted { enchantment: enchantment::RIPTIDE }]),
                HELD_UNTIL_RELEASED,
            ),
        ),
        (
            "minecraft:spyglass",
            UseRule::new(UseRequirement::Always, HELD_UNTIL_RELEASED)
                .on_start([UseAction::Sound(SPYGLASS_USE_SOUND)])
                .on_release([UseAction::Sound(SPYGLASS_STOP_SOUND)]),
        ),
        (
            "minecraft:goat_horn",
            UseRule::new(UseRequirement::Always, UseDuration::Ticks(GOAT_HORN_USE_TICKS)).on_start([
                UseAction::VariantSound(&GOAT_HORN_CALLS),
                UseAction::Cooldown {
                    category: GOAT_HORN_COOLDOWN_CATEGORY,
                    ticks: GOAT_HORN_COOLDOWN_TICKS,
                },
            ]),
        ),
        (
            "minecraft:milk_bucket",
            UseRule::new(UseRequirement::Always, UseDuration::Ticks(MILK_DRINK_TICKS)).on_complete([UseAction::ClearEffects, UseAction::ConsumeInto { item: EMPTY_BUCKET }]),
        ),
    ];
    for (name, rule) in table {
        if let Some(id) = items.get(name) {
            rules.0.insert(id, rule);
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

fn block_use(is_place: bool, position: (i32, i32, i32), face: i32, click: (f32, f32, f32), slot: i32) -> Option<(IVec3, i32, Vec3, u8)> {
    is_place.then(|| {
        (
            IVec3::new(position.0, position.1, position.2),
            face,
            Vec3::new(click.0, click.1, click.2),
            u8::try_from(slot).unwrap_or_default(),
        )
    })
}

macro_rules! block_use_of {
    ($data:expr) => {{
        let data = $data;
        block_use(
            data.action_type as u32 == ItemUseInventoryTransactionType::Place as u32,
            (data.block_position.x, data.block_position.y, data.block_position.z),
            data.block_face as i32,
            data.click_position,
            data.hotbar_slot as i32,
        )
    }};
}

pub fn decode_item_use_on_block(mut packet_reader: MessageReader<PacketReceivedMessage>, players: Query<&PlayerInventory>, mut writer: MessageWriter<ItemUseOnBlockMessage>) {
    for ev in packet_reader.read() {
        let used = match &ev.packet {
            BedrockProtocol::InventoryTransactionPacket(packet) => match &packet.data {
                InventoryTransactionData::ItemUse(data) => block_use_of!(data),
                _ => None,
            },
            BedrockProtocol::PlayerAuthInputPacket(packet) => packet.item_use_transaction.as_ref().and_then(|transaction| block_use_of!(&transaction.item_use)),
            _ => None,
        };
        let (Some((position, face, click, slot)), Ok(inventory)) = (used, players.get(ev.entity)) else {
            continue;
        };
        writer.write(ItemUseOnBlockMessage {
            entity: ev.entity,
            item: inventory.main().get(usize::from(slot)).map_or(0, |held| held.id),
            slot,
            position,
            face,
            click,
        });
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    fn rules() -> (ItemRegistry, ItemUseRules) {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.init_resource::<ItemUseRules>();
        world.run_system_once(register_use_rules).expect("rules register");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        (items, world.remove_resource::<ItemUseRules>().expect("rules inserted"))
    }

    #[test]
    fn the_goat_horn_calls_a_variant_and_starts_a_140_tick_cooldown_on_use() {
        let (items, rules) = rules();
        let rule = &rules.0[&items.get("minecraft:goat_horn").unwrap()];
        assert_eq!(rule.duration, UseDuration::Ticks(20));
        assert!(rule.on_start.contains(&UseAction::Cooldown { category: "goat_horn", ticks: 140 }));
        assert!(matches!(rule.on_start[0], UseAction::VariantSound(names) if names.len() == 8 && names[0] == "horn_call0"));
    }

    #[test]
    fn milk_clears_effects_and_returns_a_bucket_when_the_drink_completes() {
        let (items, rules) = rules();
        let rule = &rules.0[&items.get("minecraft:milk_bucket").unwrap()];
        assert_eq!(rule.on_complete, vec![UseAction::ClearEffects, UseAction::ConsumeInto { item: "minecraft:bucket" }]);
    }

    #[test]
    fn the_spyglass_sounds_on_use_and_on_stop_and_the_trident_is_silent_on_start() {
        let (items, rules) = rules();
        let spyglass = &rules.0[&items.get("minecraft:spyglass").unwrap()];
        assert_eq!(spyglass.on_start, vec![UseAction::Sound("item.spyglass.use")]);
        assert_eq!(spyglass.on_release, vec![UseAction::Sound("item.spyglass.stop_using")]);
        let trident = &rules.0[&items.get("minecraft:trident").unwrap()];
        assert!(trident.on_start.is_empty());
    }

    #[test]
    fn crossbow_loading_sounds_follow_ninety_fifty_and_ten_percent_of_the_charge() {
        let (items, rules) = rules();
        let crossbow = &rules.0[&items.get("minecraft:crossbow").unwrap()];
        let total = 25;
        let due: Vec<u32> = (0..=total).filter(|remaining| crossbow.progress.iter().any(|progress| progress.due(total, *remaining))).collect();
        assert_eq!(due, vec![2, 12, 22]);
        let plain = crate::item::item_stack::ItemStack::default();
        let mut quick = plain.clone();
        quick.edit_data(|data| data.enchant(enchantment::QUICK_CHARGE, 1));
        assert_eq!(crossbow.progress[0].sound_for(&plain), "crossbow.loading.start");
        assert_eq!(crossbow.progress[2].sound_for(&quick), "crossbow.quick_charge.end");
    }

    #[test]
    fn the_trident_needs_to_be_undamaged_and_wet_when_it_carries_riptide() {
        let (items, rules) = rules();
        let trident = &rules.0[&items.get("minecraft:trident").unwrap()];
        assert_eq!(
            trident.requirement,
            UseRequirement::All(vec![UseRequirement::Undamaged, UseRequirement::WetWhenEnchanted { enchantment: enchantment::RIPTIDE }])
        );
    }
}
