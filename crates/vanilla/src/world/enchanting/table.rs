use super::options::{EnchantOption, enchant_options};
use super::shelves::{LevelRunes, shelf_count};
use super::window::{INPUT_SLOT, MATERIAL, MATERIAL_SLOT};
use crate::inventory::block_window::BlockWindow;
use crate::inventory::stack_request::{Container, SlotAddress};
use crate::inventory::window::{OpenWindows, Window};
use crate::inventory::{CraftOffer, CraftOffers, InventoryActivity, OfferCost, PlayerInventory};
use crate::item::item_stack::ItemStack;
use crate::level::Dimensions;
use crate::loot::LootTables;
use crate::loot::enchanting::Enchantments;
use crate::network::session::Session;
use crate::player::enchant_seed::EnchantSeed;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::packets::{OptionsEntry, PlayerEnchantOptionsPacket};
use bedrock::protocol::v662::types::{ItemEnchant, ItemEnchants};
use bedrock::protocol::v898::enums::EnchantType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Component, Query, Res};
use chorus_vanilla_data::window_kind;

const WIRE_TYPES: [EnchantType; 42] = [
    EnchantType::ArmorAll,
    EnchantType::ArmorFire,
    EnchantType::ArmorFall,
    EnchantType::ArmorExplosive,
    EnchantType::ArmorProjectile,
    EnchantType::ArmorThorns,
    EnchantType::WaterBreath,
    EnchantType::WaterSpeed,
    EnchantType::WaterAffinity,
    EnchantType::WeaponDamage,
    EnchantType::WeaponUndead,
    EnchantType::WeaponArthropod,
    EnchantType::WeaponKnockback,
    EnchantType::WeaponFire,
    EnchantType::WeaponLoot,
    EnchantType::MiningEfficiency,
    EnchantType::MiningSilkTouch,
    EnchantType::MiningDurability,
    EnchantType::MiningLoot,
    EnchantType::BowDamage,
    EnchantType::BowKnockback,
    EnchantType::BowFire,
    EnchantType::BowInfinity,
    EnchantType::FishingLoot,
    EnchantType::FishingLure,
    EnchantType::FrostWalker,
    EnchantType::Mending,
    EnchantType::CurseBinding,
    EnchantType::CurseVanishing,
    EnchantType::TridentImpaling,
    EnchantType::TridentRiptide,
    EnchantType::TridentLoyalty,
    EnchantType::TridentChanneling,
    EnchantType::CrossbowMultishot,
    EnchantType::CrossbowPiercing,
    EnchantType::CrossbowQuickCharge,
    EnchantType::SoulSpeed,
    EnchantType::SwiftSneak,
    EnchantType::WindBurst,
    EnchantType::Density,
    EnchantType::Breach,
    EnchantType::Lunge,
];

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ShownOptions(pub Vec<EnchantOption>);

pub fn offered_options(tables: &LootTables, items: &ItemRegistry, input: &ItemStack, seed: EnchantSeed, shelves: u32) -> Vec<EnchantOption> {
    let already_enchanted = input.data.as_ref().is_some_and(|data| !data.enchantments.is_empty());
    match items.identifier(input.id) {
        Some(identifier) if !input.is_empty() && !already_enchanted => enchant_options(&tables.enchantments, identifier, seed.0 as u32, shelves),
        _ => Vec::new(),
    }
}

pub fn enchanted_stack(tables: &LootTables, items: &ItemRegistry, input: &ItemStack, enchants: &[(u16, u16)]) -> Option<ItemStack> {
    let identifier = items.identifier(input.id)?;
    let becomes = tables.enchantments.items.get(identifier).and_then(|enchantable| enchantable.becomes.as_deref());
    let mut stack = match becomes {
        Some(replacement) => {
            let id = items.get(replacement)?;
            ItemStack {
                id,
                count: 1,
                meta: 0,
                block_runtime_id: items.block_runtime_id(id).unwrap_or(0),
                data: input.data.clone(),
            }
        }
        None => ItemStack { count: 1, ..input.clone() },
    };
    stack.edit_data(|data| enchants.iter().for_each(|&(id, level)| data.enchant(id, level)));
    Some(stack)
}

pub fn craft_offers(tables: &LootTables, items: &ItemRegistry, input: &ItemStack, options: &[EnchantOption]) -> Vec<Option<CraftOffer>> {
    let Some(material) = items.get(MATERIAL) else {
        return options.iter().map(|_| None).collect();
    };
    options
        .iter()
        .zip(1u16..)
        .map(|(option, lapis)| {
            if option.enchants.is_empty() {
                return None;
            }
            Some(CraftOffer {
                output: enchanted_stack(tables, items, input, &option.enchants)?,
                consumed: vec![OfferCost {
                    address: SlotAddress::new(Container::Ui, INPUT_SLOT),
                    stack: ItemStack { count: 1, ..input.clone() },
                }],
                charged: vec![OfferCost {
                    address: SlotAddress::new(Container::Ui, MATERIAL_SLOT),
                    stack: ItemStack {
                        id: material,
                        count: lapis,
                        ..ItemStack::default()
                    },
                }],
                levels_required: option.cost,
                levels_spent: i32::from(lapis),
            })
        })
        .collect()
}

fn wire_type(id: u16) -> Option<EnchantType> {
    WIRE_TYPES.get(usize::from(id)).cloned()
}

pub fn options_packet(first_id: u32, slot: i32, enchantments: &Enchantments, options: &[EnchantOption]) -> BedrockProtocol {
    let options = options
        .iter()
        .zip(first_id..)
        .map(|(option, net_id)| {
            let mut lists: [Vec<ItemEnchant<BedrockProtocol>>; 3] = Default::default();
            for &(id, level) in &option.enchants {
                let activation = enchantments.get(id).map_or(0, |enchantment| usize::from(enchantment.activation));
                if let (Some(enchant_type), Some(list)) = (wire_type(id), lists.get_mut(activation)) {
                    list.push(ItemEnchant {
                        enchant_type,
                        enchant_level: level as i8,
                    });
                }
            }
            let [equip_enchantments, held_enchantments, self_enchantments] = lists;
            OptionsEntry {
                cost: option.cost.max(0) as u32,
                enchants: ItemEnchants {
                    slot,
                    equip_enchantments,
                    held_enchantments,
                    self_enchantments,
                },
                enchant_name: option.name.clone(),
                enchant_net_id: net_id,
            }
        })
        .collect();
    BedrockProtocol::PlayerEnchantOptionsPacket(PlayerEnchantOptionsPacket { options }.into())
}

type Enchanter = (
    &'static mut Session,
    Option<&'static OpenWindows>,
    &'static PlayerInventory,
    &'static EnchantSeed,
    &'static mut CraftOffers,
    &'static mut ShownOptions,
);

pub fn refresh_enchant_options(
    level: Dimensions,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    tables: Res<LootTables>,
    windows: Query<(&Window, &BlockWindow)>,
    mut players: Query<Enchanter>,
) {
    for (mut session, open, inventory, seed, mut offers, mut shown) in &mut players {
        let table = open
            .and_then(OpenWindows::current)
            .and_then(|window| windows.get(window).ok())
            .filter(|(window, _)| window.kind == window_kind::ENCHANTING_TABLE);
        let Some((_, BlockWindow(anchor))) = table else {
            if !shown.0.is_empty() {
                shown.0.clear();
                offers.clear();
            }
            continue;
        };
        let input = inventory.ui().get(INPUT_SLOT).cloned().unwrap_or_default();
        let runes = LevelRunes {
            level: &level,
            blocks: &blocks,
            dimension: anchor.dimension,
        };
        let options = offered_options(&tables, &items, &input, *seed, shelf_count(&runes, anchor.position));
        if options == shown.0 {
            continue;
        }
        offers.replace(craft_offers(&tables, &items, &input, &options));
        session.send(options_packet(offers.first_id(), enchant_slot(&tables, &items, &input), &tables.enchantments, &options));
        shown.0 = options;
    }
}

pub fn reroll_enchant_seeds(mut activity: MessageReader<InventoryActivity>, mut players: Query<&mut EnchantSeed>) {
    for message in activity.read() {
        let InventoryActivity::OfferCrafted { entity, window } = message else {
            continue;
        };
        if *window != window_kind::ENCHANTING_TABLE {
            continue;
        }
        if let Ok(mut seed) = players.get_mut(*entity) {
            seed.reroll();
        }
    }
}

fn enchant_slot(tables: &LootTables, items: &ItemRegistry, input: &ItemStack) -> i32 {
    items
        .identifier(input.id)
        .and_then(|identifier| tables.enchantments.items.get(identifier))
        .and_then(|enchantable| tables.enchantments.slots.get(&enchantable.slot))
        .map_or(0, |slot| *slot as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::window::WindowOf;
    use crate::level::DimensionId;
    use crate::level::{DefaultLevel, Level};
    use crate::loot::vanilla::vanilla_loot_tables;
    use crate::registry::recipe_registry::RecipeRegistry;
    use crate::world::block_entity::BlockEntityKey;
    use bedrock::protocol::v662::enums::ContainerID;
    use bevy_ecs::prelude::{Entity, World};
    use bevy_ecs::system::RunSystemOnce;
    use glam::IVec3;

    fn registry() -> ItemRegistry {
        ItemRegistry::vanilla()
    }

    fn stack(items: &ItemRegistry, identifier: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect("item exists"),
            count,
            ..ItemStack::default()
        }
    }

    #[test]
    fn only_a_single_unenchanted_enchantable_item_is_offered_options() {
        let (tables, items) = (vanilla_loot_tables(), registry());
        let seed = EnchantSeed(5);
        let sword = stack(&items, "minecraft:diamond_sword", 1);
        assert_eq!(offered_options(&tables, &items, &sword, seed, 15).len(), 3);
        assert!(offered_options(&tables, &items, &ItemStack::air(), seed, 15).is_empty());
        assert!(offered_options(&tables, &items, &stack(&items, "minecraft:stick", 1), seed, 15).is_empty());
        let mut worn = sword;
        worn.edit_data(|data| data.enchant(9, 1));
        assert!(offered_options(&tables, &items, &worn, seed, 15).is_empty());
    }

    #[test]
    fn an_enchanted_stack_keeps_the_item_and_gains_the_enchantments() {
        let (tables, items) = (vanilla_loot_tables(), registry());
        let mut sword = stack(&items, "minecraft:diamond_sword", 1);
        sword.edit_data(|data| data.damage = 12);
        let enchanted = enchanted_stack(&tables, &items, &sword, &[(9, 3), (17, 1)]).unwrap();
        assert_eq!(enchanted.id, sword.id);
        assert_eq!((enchanted.damage(), enchanted.enchantment_level(9), enchanted.enchantment_level(17)), (12, 3, 1));
    }

    #[test]
    fn a_book_becomes_an_enchanted_book() {
        let (tables, items) = (vanilla_loot_tables(), registry());
        let enchanted = enchanted_stack(&tables, &items, &stack(&items, "minecraft:book", 1), &[(26, 1)]).unwrap();
        assert_eq!(items.identifier(enchanted.id), Some("minecraft:enchanted_book"));
        assert_eq!(enchanted.enchantment_level(26), 1);
    }

    #[test]
    fn each_option_costs_its_index_in_lapis_and_levels() {
        let (tables, items) = (vanilla_loot_tables(), registry());
        let sword = stack(&items, "minecraft:diamond_sword", 1);
        let options = offered_options(&tables, &items, &sword, EnchantSeed(5), 15);
        let offers = craft_offers(&tables, &items, &sword, &options);
        let lapis = items.get(MATERIAL).unwrap();
        for (index, (offer, option)) in offers.iter().zip(&options).enumerate() {
            let offer = offer.as_ref().expect("a sword always gets enchantments");
            let expected = index as u16 + 1;
            assert_eq!(offer.levels_required, option.cost);
            assert_eq!(offer.levels_spent, i32::from(expected));
            assert_eq!(offer.consumed.len(), 1);
            assert_eq!(
                (offer.consumed[0].address, offer.consumed[0].stack.id, offer.consumed[0].stack.count),
                (SlotAddress::new(Container::Ui, INPUT_SLOT), sword.id, 1)
            );
            assert_eq!(offer.charged.len(), 1);
            assert_eq!(
                (offer.charged[0].address, offer.charged[0].stack.id, offer.charged[0].stack.count),
                (SlotAddress::new(Container::Ui, MATERIAL_SLOT), lapis, expected)
            );
            assert!(option.enchants.iter().all(|&(id, level)| offer.output.enchantment_level(id) == level));
        }
    }

    #[test]
    fn an_option_without_enchantments_cannot_be_taken() {
        let (tables, items) = (vanilla_loot_tables(), registry());
        let sword = stack(&items, "minecraft:diamond_sword", 1);
        let empty = EnchantOption {
            cost: 1,
            enchants: Vec::new(),
            name: "the".into(),
        };
        assert_eq!(craft_offers(&tables, &items, &sword, &[empty]), vec![None]);
    }

    #[test]
    fn the_packet_numbers_options_in_order_and_lists_enchantments_by_activation() {
        let options = vec![
            EnchantOption {
                cost: 2,
                enchants: vec![(9, 1), (12, 2), (39, 2), (36, 1)],
                name: "the elder ".into(),
            },
            EnchantOption {
                cost: 7,
                enchants: vec![(17, 2)],
                name: "fire ".into(),
            },
        ];
        let BedrockProtocol::PlayerEnchantOptionsPacket(packet) = options_packet(40, 16, &vanilla_loot_tables().enchantments, &options) else {
            panic!("expected the options packet");
        };
        assert_eq!(packet.options.iter().map(|entry| (entry.cost, entry.enchant_net_id)).collect::<Vec<_>>(), vec![(2, 40), (7, 41)]);
        assert_eq!(packet.options[0].enchants.slot, 16);
        let first = &packet.options[0].enchants;
        assert_eq!((first.equip_enchantments.len(), first.held_enchantments.len(), first.self_enchantments.len()), (1, 2, 1));
        let second = &packet.options[1].enchants;
        assert_eq!((second.equip_enchantments.len(), second.held_enchantments.len(), second.self_enchantments.len()), (0, 1, 0));
        assert_eq!(packet.options[0].enchant_name, "the elder ");
    }

    struct Table {
        world: World,
        player: Entity,
    }

    fn table() -> Table {
        use crate::core::config::NetworkLimitsConfig;
        use crate::network::session::login::LoginConfig;
        use crate::network::transport::SessionId;
        use bedrock::network::login::{LoginOptions, NetworkSettings};
        use std::sync::Arc;

        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(RecipeRegistry::init).unwrap();
        world.insert_resource(BlockRegistry::new());
        let level = world.spawn(Level::in_memory("enchanting_table", 0)).id();
        world.insert_resource(DefaultLevel(level));
        world.insert_resource(vanilla_loot_tables());
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("player"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let player = world.spawn((session, PlayerInventory::default(), EnchantSeed(5), CraftOffers::default(), ShownOptions::default())).id();
        world.spawn((
            Window {
                kind: window_kind::ENCHANTING_TABLE,
                id: ContainerID(5),
            },
            WindowOf(player),
            BlockWindow(BlockEntityKey::new(DimensionId(0), IVec3::new(0, 64, 0))),
        ));
        Table { world, player }
    }

    impl Table {
        fn put_input(&mut self, identifier: &str) {
            let stack = stack(self.world.resource::<ItemRegistry>(), identifier, 1);
            self.world.get_mut::<PlayerInventory>(self.player).unwrap().ui_mut().set(INPUT_SLOT, stack);
        }

        fn refresh(&mut self) -> Vec<usize> {
            self.world.run_system_once(refresh_enchant_options).unwrap();
            self.world
                .get_mut::<Session>(self.player)
                .unwrap()
                .queued()
                .iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::PlayerEnchantOptionsPacket(packet) => Some(packet.options.len()),
                    _ => None,
                })
                .collect()
        }

        fn sent_clear(&mut self) {
            self.world.get_mut::<Session>(self.player).unwrap().take_outgoing();
        }
    }

    #[test]
    fn placing_an_item_sends_its_options_once_and_unchanged_options_are_not_resent() {
        let mut table = table();
        assert!(table.refresh().is_empty());
        table.put_input("minecraft:diamond_sword");
        assert_eq!(table.refresh(), vec![3]);
        table.sent_clear();
        assert!(table.refresh().is_empty());
        let offers = table.world.get::<CraftOffers>(table.player).unwrap();
        assert!(offers.get(offers.first_id()).is_some());
    }

    #[test]
    fn removing_the_item_sends_an_empty_list_and_retires_the_offers() {
        let mut table = table();
        table.put_input("minecraft:diamond_sword");
        table.refresh();
        table.sent_clear();
        let stale = table.world.get::<CraftOffers>(table.player).unwrap().first_id();
        table.world.get_mut::<PlayerInventory>(table.player).unwrap().ui_mut().take_all();
        assert_eq!(table.refresh(), vec![0]);
        assert!(table.world.get::<CraftOffers>(table.player).unwrap().get(stale).is_none());
    }

    #[test]
    fn closing_the_window_clears_the_options_without_sending_anything() {
        let mut table = table();
        table.put_input("minecraft:diamond_sword");
        table.refresh();
        table.sent_clear();
        let stale = table.world.get::<CraftOffers>(table.player).unwrap().first_id();
        let window = table.world.get::<OpenWindows>(table.player).and_then(OpenWindows::current).unwrap();
        table.world.despawn(window);
        assert!(table.refresh().is_empty());
        assert!(table.world.get::<ShownOptions>(table.player).unwrap().0.is_empty());
        assert!(table.world.get::<CraftOffers>(table.player).unwrap().get(stale).is_none());
    }

    #[test]
    fn a_new_seed_gives_new_options_and_ids() {
        let mut table = table();
        table.put_input("minecraft:diamond_sword");
        table.refresh();
        table.sent_clear();
        let first = table.world.get::<CraftOffers>(table.player).unwrap().first_id();
        *table.world.get_mut::<EnchantSeed>(table.player).unwrap() = EnchantSeed(6);
        assert_eq!(table.refresh(), vec![3]);
        assert_ne!(table.world.get::<CraftOffers>(table.player).unwrap().first_id(), first);
    }

    struct Purchase {
        table: Table,
        input: ItemStack,
    }

    fn purchase(levels: i32, lapis: u16, gamemode: crate::player::gamemode::Gamemode) -> Purchase {
        use crate::inventory::window::WindowBehaviors;
        use crate::inventory::{InventoryRequested, InventoryResolved};
        use crate::player::chunk_view::ChunkView;
        use crate::player::experience::Experience;
        use crate::player::interaction::InteractionRules;
        use bevy_ecs::message::Messages;

        let mut table = table();
        let world = &mut table.world;
        world.init_resource::<crate::world::block_entity::ActiveBlockEntities>();
        world.init_resource::<InteractionRules>();
        world.init_resource::<Messages<InventoryRequested>>();
        world.init_resource::<Messages<InventoryResolved>>();
        world.init_resource::<Messages<InventoryActivity>>();
        let mut windows = WindowBehaviors::default();
        super::super::window::register(&mut windows);
        world.insert_resource(windows);
        let mut experience = Experience::default();
        experience.set_level(levels);
        let input = stack(world.resource::<ItemRegistry>(), "minecraft:diamond_sword", 1);
        let material = stack(world.resource::<ItemRegistry>(), MATERIAL, lapis);
        let player = table.player;
        table.world.entity_mut(player).insert((
            experience,
            gamemode,
            ChunkView::default(),
            crate::entity::components::transform::Transform::at(glam::Vec3::new(0.5, 64.6, 0.5)),
        ));
        let mut inventory = table.world.get_mut::<PlayerInventory>(player).unwrap();
        inventory.ui_mut().set(INPUT_SLOT, input.clone());
        inventory.ui_mut().set(MATERIAL_SLOT, material);
        table.refresh();
        Purchase { table, input }
    }

    impl Purchase {
        fn take_option(&mut self, index: u32, lapis_consumed: u16) -> crate::inventory::InventoryOutcome {
            use crate::inventory::stack_request::{SlotRef, StackAction};
            use crate::inventory::systems::handle_inventory_requests;
            use crate::inventory::{InventoryRequest, InventoryRequested, InventoryResolved};
            use bevy_ecs::message::Messages;

            let player = self.table.player;
            let offer = {
                let offers = self.table.world.get::<CraftOffers>(player).unwrap();
                offers.get(offers.first_id() + index).expect("the option is on offer").clone()
            };
            let inventory = self.table.world.get::<PlayerInventory>(player).unwrap();
            let open = |slot: usize| SlotRef {
                address: SlotAddress::new(Container::Ui, slot),
                stack_id: inventory.ui().stack_id(slot),
            };
            let mut actions = vec![StackAction::CraftOffer { offer }, StackAction::Consume { amount: 1, source: open(INPUT_SLOT) }];
            if lapis_consumed > 0 {
                actions.push(StackAction::Consume {
                    amount: lapis_consumed,
                    source: open(MATERIAL_SLOT),
                });
            }
            actions.push(StackAction::Take {
                amount: 1,
                source: SlotRef {
                    address: SlotAddress::new(Container::CreatedOutput, 0),
                    stack_id: 0,
                },
                destination: open(INPUT_SLOT),
            });
            self.table.world.write_message(InventoryRequested {
                entity: player,
                tag: 1,
                request: InventoryRequest::Stack { request_id: -1, actions },
            });
            self.table.world.run_system_once(handle_inventory_requests).unwrap();
            self.table.world.run_system_once(reroll_enchant_seeds).unwrap();
            self.table.world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("the request resolves").outcome
        }

        fn ui_slot(&self, slot: usize) -> ItemStack {
            self.table.world.get::<PlayerInventory>(self.table.player).unwrap().ui().get(slot).cloned().unwrap()
        }

        fn level(&self) -> i32 {
            self.table.world.get::<crate::player::experience::Experience>(self.table.player).unwrap().level()
        }

        fn seed(&self) -> EnchantSeed {
            *self.table.world.get::<EnchantSeed>(self.table.player).unwrap()
        }
    }

    #[test]
    fn taking_an_option_enchants_the_item_pays_lapis_and_levels_and_rerolls_the_seed() {
        use crate::inventory::InventoryOutcome;
        use crate::player::gamemode::Gamemode;

        let mut purchase = purchase(30, 5, Gamemode::Survival);
        let shown = purchase.table.world.get::<ShownOptions>(purchase.table.player).unwrap().0.clone();
        assert!(matches!(purchase.take_option(1, 2), InventoryOutcome::Applied(_)));
        let enchanted = purchase.ui_slot(INPUT_SLOT);
        assert_eq!(enchanted.id, purchase.input.id);
        assert!(shown[1].enchants.iter().all(|&(id, level)| enchanted.enchantment_level(id) == level));
        assert_eq!(purchase.ui_slot(MATERIAL_SLOT).count, 3);
        assert_eq!(purchase.level(), 28);
        assert_ne!(purchase.seed(), EnchantSeed(5));
        purchase.table.sent_clear();
        assert_eq!(purchase.table.refresh(), vec![0]);
    }

    #[test]
    fn an_option_that_costs_more_levels_than_the_player_has_changes_nothing() {
        use crate::inventory::InventoryOutcome;
        use crate::player::gamemode::Gamemode;

        let mut purchase = purchase(0, 5, Gamemode::Survival);
        assert!(matches!(purchase.take_option(2, 3), InventoryOutcome::Rejected));
        assert_eq!(purchase.ui_slot(INPUT_SLOT).data, purchase.input.data);
        assert_eq!((purchase.ui_slot(MATERIAL_SLOT).count, purchase.level(), purchase.seed()), (5, 0, EnchantSeed(5)));
    }

    #[test]
    fn creative_players_enchant_for_free_and_still_reroll_the_seed() {
        use crate::inventory::InventoryOutcome;
        use crate::player::gamemode::Gamemode;

        let mut purchase = purchase(0, 0, Gamemode::Creative);
        assert!(matches!(purchase.take_option(0, 0), InventoryOutcome::Applied(_)));
        assert!(purchase.ui_slot(INPUT_SLOT).data.is_some());
        assert_eq!(purchase.level(), 0);
        assert_ne!(purchase.seed(), EnchantSeed(5));
    }
}
