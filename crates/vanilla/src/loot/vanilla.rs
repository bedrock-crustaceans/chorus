use crate::loot::{LootTable, LootTables};

const ENCHANTMENTS: &str = include_str!("enchantments.json");
const LEGACY_ITEMS: &str = include_str!("loot_tables/legacy_items.json");

const TABLES: [(&str, &str); 7] = [
    ("loot_tables/gameplay/fishing.json", include_str!("loot_tables/gameplay/fishing.json")),
    ("loot_tables/gameplay/jungle_fishing.json", include_str!("loot_tables/gameplay/jungle_fishing.json")),
    ("loot_tables/gameplay/fishing/fish.json", include_str!("loot_tables/gameplay/fishing/fish.json")),
    ("loot_tables/gameplay/fishing/jungle_fish.json", include_str!("loot_tables/gameplay/fishing/jungle_fish.json")),
    ("loot_tables/gameplay/fishing/junk.json", include_str!("loot_tables/gameplay/fishing/junk.json")),
    ("loot_tables/gameplay/fishing/jungle_junk.json", include_str!("loot_tables/gameplay/fishing/jungle_junk.json")),
    ("loot_tables/gameplay/fishing/treasure.json", include_str!("loot_tables/gameplay/fishing/treasure.json")),
];

pub fn vanilla_loot_tables() -> LootTables {
    let tables = TABLES
        .iter()
        .map(|(name, text)| (name.to_string(), serde_json::from_str::<LootTable>(text).unwrap_or_else(|error| panic!("{name}: {error}"))))
        .collect();
    LootTables {
        tables,
        legacy_items: serde_json::from_str(LEGACY_ITEMS).expect("legacy_items.json is valid"),
        enchantments: serde_json::from_str(ENCHANTMENTS).expect("enchantments.json is valid"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::item_registry::ItemRegistry;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    struct Fixed(f32);

    impl crate::loot::LootRandom for Fixed {
        fn unit(&mut self) -> f32 {
            self.0
        }
    }

    #[test]
    fn every_nested_table_and_every_item_resolves() {
        let tables = vanilla_loot_tables();
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        for (name, table) in &tables.tables {
            for entry in table.pools.iter().flat_map(|pool| &pool.entries) {
                let Some(target) = entry.name.as_deref() else { continue };
                match entry.kind {
                    crate::loot::EntryKind::LootTable => assert!(tables.tables.contains_key(target), "{name} -> {target}"),
                    crate::loot::EntryKind::Item => {
                        let data = entry.functions.iter().find_map(|function| match function {
                            crate::loot::LootFunction::SetData { data } => Some(*data),
                            _ => None,
                        });
                        let drop = crate::loot::LootDrop {
                            item: target.to_owned(),
                            count: 1,
                            data,
                            damage_fraction: None,
                            enchant_levels: None,
                        };
                        let identifier = tables.identifier_of(&drop);
                        assert!(items.get(&identifier).is_some(), "{name}: {identifier}");
                    }
                    crate::loot::EntryKind::Empty => {}
                }
            }
        }
    }

    #[test]
    fn the_enchantment_table_is_complete_and_its_items_resolve() {
        let tables = vanilla_loot_tables();
        let table = &tables.enchantments;
        assert_eq!(table.enchantments.iter().map(|enchantment| enchantment.id).collect::<Vec<_>>(), (0..42).collect::<Vec<_>>());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        for (name, item) in &table.items {
            assert!(items.get(name).is_some(), "{name}");
            assert!(table.slots.contains_key(&item.slot), "{name}");
            if let Some(becomes) = &item.becomes {
                assert!(items.get(becomes).is_some(), "{becomes}");
            }
        }
    }

    #[test]
    fn tools_and_armor_are_enchantable_by_their_material() {
        let table = vanilla_loot_tables().enchantments;
        let value = |item: &str| table.items.get(item).map(|item| item.value);
        assert_eq!(value("minecraft:wooden_sword"), Some(15));
        assert_eq!(value("minecraft:stone_pickaxe"), Some(5));
        assert_eq!(value("minecraft:iron_spear"), Some(14));
        assert_eq!(value("minecraft:golden_shovel"), Some(22));
        assert_eq!(value("minecraft:copper_hoe"), Some(13));
        assert_eq!(value("minecraft:diamond_axe"), Some(10));
        assert_eq!(value("minecraft:netherite_sword"), Some(15));
        assert_eq!(value("minecraft:leather_boots"), Some(15));
        assert_eq!(value("minecraft:chainmail_helmet"), Some(12));
        assert_eq!(value("minecraft:copper_leggings"), Some(8));
        assert_eq!(value("minecraft:golden_chestplate"), Some(25));
        assert_eq!(value("minecraft:turtle_helmet"), Some(9));
        assert_eq!(value("minecraft:elytra"), None);
    }

    #[test]
    fn the_fishing_treasure_book_enchants_into_an_enchanted_book() {
        let tables = vanilla_loot_tables();
        let drop = crate::loot::LootDrop {
            item: "minecraft:book".into(),
            count: 1,
            data: None,
            damage_fraction: None,
            enchant_levels: Some((30, true)),
        };
        let enchanted = tables.enchant(&drop, &mut crate::loot::enchanting::ThreadRandom).expect("a level 30 book always gets an enchantment");
        assert_eq!(enchanted.item.as_deref(), Some("minecraft:enchanted_book"));
        assert!(!enchanted.enchantments.is_empty());
    }

    #[test]
    fn the_top_roll_follows_the_weights_and_luck_removes_the_junk() {
        let tables = vanilla_loot_tables();
        let roll = |unit: f32, luck: f32| tables.roll("loot_tables/gameplay/fishing.json", luck, &mut Fixed(unit));
        assert_eq!(roll(0.99, 0.0)[0].item, "minecraft:pufferfish");
        assert_eq!(roll(0.0, 0.0)[0].item, "minecraft:leather_boots");
        assert_eq!(roll(0.0, 5.0)[0].item, "minecraft:nautilus_shell");
    }
}
