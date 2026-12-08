pub mod enchanting;
pub mod vanilla;

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Resource;
use enchanting::{EnchantRandom, Enchanted, Enchantments};
use serde::Deserialize;
use std::collections::HashMap;

const MAX_NESTING: u32 = 8;

pub trait LootRandom {
    fn unit(&mut self) -> f32;

    fn int_between(&mut self, low: i32, high: i32) -> i32 {
        if high <= low {
            return low;
        }
        low + ((self.unit() * (high - low + 1) as f32) as i32).min(high - low)
    }
}

impl LootRandom for crate::actor::ai::AiRng {
    fn unit(&mut self) -> f32 {
        crate::actor::ai::AiRng::unit(self)
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(untagged)]
pub enum Count {
    Fixed(i32),
    Range { min: i32, max: i32 },
}

impl Count {
    pub fn roll(self, random: &mut impl LootRandom) -> i32 {
        match self {
            Self::Fixed(value) => value,
            Self::Range { min, max } => random.int_between(min, max),
        }
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FractionRange {
    pub min: f32,
    pub max: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(untagged)]
pub enum LevelBounds {
    Fixed(f32),
    Range { min: f32, max: f32 },
}

impl LevelBounds {
    pub fn roll(self, random: &mut impl LootRandom) -> i32 {
        let (min, max) = match self {
            Self::Fixed(value) => (value, value),
            Self::Range { min, max } => (min, max),
        };
        random.int_between(min.floor() as i32, max.floor() as i32)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "function", rename_all = "snake_case")]
pub enum LootFunction {
    SetCount {
        count: Count,
    },
    SetData {
        data: i32,
    },
    SetDamage {
        damage: FractionRange,
    },
    EnchantWithLevels {
        levels: LevelBounds,
        #[serde(default)]
        treasure: bool,
    },
    #[serde(other)]
    Unsupported,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Item,
    LootTable,
    Empty,
}

fn default_weight() -> i32 {
    1
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct LootEntry {
    #[serde(rename = "type")]
    pub kind: EntryKind,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "default_weight")]
    pub weight: i32,
    #[serde(default)]
    pub quality: i32,
    #[serde(default)]
    pub functions: Vec<LootFunction>,
}

impl LootEntry {
    pub fn effective_weight(&self, luck: f32) -> i32 {
        (self.weight as f32 + self.quality as f32 * luck).floor().max(0.0) as i32
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct LootPool {
    pub rolls: Count,
    pub entries: Vec<LootEntry>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct LootTable {
    pub pools: Vec<LootPool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LootDrop {
    pub item: String,
    pub count: i32,
    pub data: Option<i32>,
    pub damage_fraction: Option<f32>,
    pub enchant_levels: Option<(i32, bool)>,
}

impl LootDrop {
    fn apply(&mut self, function: &LootFunction, random: &mut impl LootRandom) {
        match function {
            LootFunction::SetCount { count } => self.count = count.roll(random),
            LootFunction::SetData { data } => self.data = Some(*data),
            LootFunction::SetDamage { damage } => self.damage_fraction = Some(damage.min + (damage.max - damage.min) * random.unit()),
            LootFunction::EnchantWithLevels { levels, treasure } => self.enchant_levels = Some((levels.roll(random), *treasure)),
            LootFunction::Unsupported => {}
        }
    }
}

pub fn pick<'a>(entries: &'a [LootEntry], luck: f32, random: &mut impl LootRandom) -> Option<&'a LootEntry> {
    let total: i32 = entries.iter().map(|entry| entry.effective_weight(luck)).sum();
    if total <= 0 {
        return None;
    }
    let mut remaining = random.int_between(0, total - 1);
    entries.iter().find(|entry| {
        remaining -= entry.effective_weight(luck);
        remaining < 0
    })
}

#[derive(Resource, Default, Clone, Debug)]
pub struct LootTables {
    pub tables: HashMap<String, LootTable>,
    pub legacy_items: HashMap<String, String>,
    pub enchantments: Enchantments,
}

pub struct LootPlugin;

impl Plugin for LootPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(vanilla::vanilla_loot_tables());
    }
}

impl LootTables {
    pub fn roll(&self, name: &str, luck: f32, random: &mut impl LootRandom) -> Vec<LootDrop> {
        let mut drops = Vec::new();
        self.roll_into(name, luck, random, MAX_NESTING, &mut drops);
        drops
    }

    fn roll_into(&self, name: &str, luck: f32, random: &mut impl LootRandom, depth: u32, drops: &mut Vec<LootDrop>) {
        let Some(table) = self.tables.get(name).filter(|_| depth > 0) else { return };
        for pool in &table.pools {
            for _ in 0..pool.rolls.roll(random).max(0) {
                let Some(entry) = pick(&pool.entries, luck, random) else { continue };
                match (entry.kind, entry.name.as_deref()) {
                    (EntryKind::LootTable, Some(nested)) => self.roll_into(nested, luck, random, depth - 1, drops),
                    (EntryKind::Item, Some(item)) => {
                        let mut drop = LootDrop {
                            item: item.to_owned(),
                            count: 1,
                            data: None,
                            damage_fraction: None,
                            enchant_levels: None,
                        };
                        for function in &entry.functions {
                            drop.apply(function, random);
                        }
                        drops.push(drop);
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn enchant(&self, drop: &LootDrop, random: &mut impl EnchantRandom) -> Option<Enchanted> {
        let (levels, treasure) = drop.enchant_levels?;
        self.enchantments.randomly_enchant(&self.identifier_of(drop), levels, treasure, random)
    }

    pub fn identifier_of(&self, drop: &LootDrop) -> String {
        drop.data
            .and_then(|data| self.legacy_items.get(&format!("{}:{}", drop.item, data)))
            .or_else(|| self.legacy_items.get(&drop.item))
            .cloned()
            .unwrap_or_else(|| drop.item.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scripted(Vec<f32>);

    impl LootRandom for Scripted {
        fn unit(&mut self) -> f32 {
            if self.0.is_empty() { 0.0 } else { self.0.remove(0) }
        }
    }

    fn entry(name: &str, weight: i32, quality: i32) -> LootEntry {
        LootEntry {
            kind: EntryKind::Item,
            name: Some(name.to_owned()),
            weight,
            quality,
            functions: Vec::new(),
        }
    }

    #[test]
    fn luck_scales_each_weight_by_its_quality_and_floors_at_zero() {
        let junk = entry("junk", 10, -2);
        let treasure = entry("treasure", 5, 2);
        assert_eq!(junk.effective_weight(0.0), 10);
        assert_eq!(junk.effective_weight(3.0), 4);
        assert_eq!(junk.effective_weight(10.0), 0);
        assert_eq!(treasure.effective_weight(3.0), 11);
        assert_eq!(treasure.effective_weight(0.5), 6);
    }

    #[test]
    fn the_pick_walks_the_weights_in_order() {
        let entries = [entry("a", 10, 0), entry("b", 5, 0), entry("c", 85, 0)];
        let name = |roll: f32| pick(&entries, 0.0, &mut Scripted(vec![roll])).and_then(|entry| entry.name.clone());
        assert_eq!(name(0.0).as_deref(), Some("a"));
        assert_eq!(name(0.09).as_deref(), Some("a"));
        assert_eq!(name(0.101).as_deref(), Some("b"));
        assert_eq!(name(0.149).as_deref(), Some("b"));
        assert_eq!(name(0.151).as_deref(), Some("c"));
        assert_eq!(name(0.999).as_deref(), Some("c"));
    }

    #[test]
    fn a_pool_with_no_weight_left_picks_nothing() {
        assert!(pick(&[entry("a", 10, -5)], 2.0, &mut Scripted(vec![0.5])).is_none());
    }

    #[test]
    fn enchant_with_levels_takes_a_number_or_a_range_and_rolls_on_the_loot_random() {
        let table = r#"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"a","functions":[{"function":"enchant_with_levels","levels":{"min":10.9,"max":14.2},"treasure":true}]},{"type":"item","name":"b","weight":0,"functions":[{"function":"enchant_with_levels","levels":30}]}]}]}"#;
        let mut tables = LootTables::default();
        tables.tables.insert("t".into(), serde_json::from_str(table).unwrap());
        let drops = tables.roll("t", 0.0, &mut Scripted(vec![0.99]));
        assert_eq!(drops[0].enchant_levels, Some((14, true)));
        let drops = tables.roll("t", 0.0, &mut Scripted(vec![0.0]));
        assert_eq!(drops[0].enchant_levels, Some((10, true)));
        let fixed: LootFunction = serde_json::from_str(r#"{"function":"enchant_with_levels","levels":30}"#).unwrap();
        assert_eq!(
            fixed,
            LootFunction::EnchantWithLevels {
                levels: LevelBounds::Fixed(30.0),
                treasure: false
            }
        );
        assert_eq!(LevelBounds::Range { min: 5.0, max: 2.0 }.roll(&mut Scripted(vec![0.9])), 5);
    }

    #[test]
    fn nested_tables_roll_through_and_functions_apply() {
        let outer = r#"{"pools":[{"rolls":1,"entries":[{"type":"loot_table","name":"inner","weight":1}]}]}"#;
        let inner = r#"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"minecraft:dye","functions":[{"function":"set_data","data":3},{"function":"set_count","count":{"min":2,"max":4}},{"function":"set_damage","damage":{"min":0.0,"max":0.5}},{"function":"made_up"}]}]}]}"#;
        let mut tables = LootTables::default();
        tables.tables.insert("outer".into(), serde_json::from_str(outer).unwrap());
        tables.tables.insert("inner".into(), serde_json::from_str(inner).unwrap());
        tables.legacy_items.insert("minecraft:dye:3".into(), "minecraft:cocoa_beans".into());
        let drops = tables.roll("outer", 0.0, &mut Scripted(vec![0.9, 0.5]));
        assert_eq!(drops.len(), 1);
        assert_eq!((drops[0].data, drops[0].count), (Some(3), 4));
        assert_eq!(drops[0].damage_fraction, Some(0.25));
        assert_eq!(tables.identifier_of(&drops[0]), "minecraft:cocoa_beans");
    }
}
