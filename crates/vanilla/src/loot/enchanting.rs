use serde::Deserialize;
use std::collections::HashMap;

const EXTRA_PICK_DIVISOR: u32 = 50;
const MODIFIER_SPREAD: f32 = 0.3;
const MODIFIER_OFFSET: f32 = 0.15;

pub trait EnchantRandom {
    fn unit(&mut self) -> f32;
    fn below(&mut self, bound: u32) -> u32;
}

impl EnchantRandom for crate::actor::ai::AiRng {
    fn unit(&mut self) -> f32 {
        crate::actor::ai::AiRng::unit(self)
    }

    fn below(&mut self, bound: u32) -> u32 {
        crate::actor::ai::AiRng::below(self, bound)
    }
}

pub struct ThreadRandom;

impl EnchantRandom for ThreadRandom {
    fn unit(&mut self) -> f32 {
        rand::random::<f32>()
    }

    fn below(&mut self, bound: u32) -> u32 {
        rand::random::<u32>() % bound.max(1)
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub per_level: i32,
    pub base: i32,
}

impl Cost {
    pub fn at(self, level: i32) -> i32 {
        self.per_level * level + self.base
    }
}

fn enabled() -> bool {
    true
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Enchantment {
    pub id: u16,
    pub name: String,
    pub frequency: u32,
    #[serde(default)]
    pub group: u32,
    pub min_cost: Cost,
    pub max_level: u16,
    #[serde(default)]
    pub treasure: bool,
    #[serde(default = "enabled")]
    pub discoverable: bool,
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub primary: u32,
    #[serde(default)]
    pub secondary: u32,
    #[serde(default)]
    pub activation: u8,
    #[serde(default)]
    pub incompatible: Vec<u16>,
}

impl Enchantment {
    pub fn weight(&self) -> u32 {
        match self.frequency {
            1 => 1,
            3 => 2,
            10 => 5,
            30 => 10,
            other => other,
        }
    }

    pub fn is_compatible_with(&self, other: &Enchantment) -> bool {
        if self.incompatible.contains(&other.id) || other.incompatible.contains(&self.id) {
            return false;
        }
        self.group == 0 || other.group != self.group
    }

    fn fits(&self, slot: u32) -> bool {
        slot == u32::MAX || (self.primary | self.secondary) & slot != 0
    }

    fn best_level_for(&self, power: i32) -> Option<u16> {
        (1..=self.max_level).rev().find(|level| self.min_cost.at(i32::from(*level)) <= power)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct EnchantableItem {
    pub slot: String,
    pub value: i32,
    #[serde(default)]
    pub becomes: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Enchantments {
    pub slots: HashMap<String, u32>,
    pub items: HashMap<String, EnchantableItem>,
    pub enchantments: Vec<Enchantment>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enchanted {
    pub item: Option<String>,
    pub enchantments: Vec<(u16, u16)>,
}

type Candidate<'a> = (&'a Enchantment, u16);

impl Enchantments {
    pub fn get(&self, id: u16) -> Option<&Enchantment> {
        self.enchantments.iter().find(|enchantment| enchantment.id == id)
    }

    fn available(&self, slot: u32, power: i32, treasure: bool) -> Vec<Candidate<'_>> {
        self.enchantments
            .iter()
            .filter(|enchantment| enchantment.enabled && enchantment.fits(slot))
            .filter(|enchantment| (treasure || !enchantment.treasure) && enchantment.discoverable)
            .filter_map(|enchantment| enchantment.best_level_for(power).map(|level| (enchantment, level)))
            .collect()
    }

    pub fn select(&self, item: &str, levels: i32, treasure: bool, random: &mut impl EnchantRandom) -> Vec<(u16, u16)> {
        let Some(enchantable) = self.items.get(item) else { return Vec::new() };
        let slot = self.slots.get(&enchantable.slot).copied().unwrap_or(0);
        if slot == 0 || enchantable.value < 1 {
            return Vec::new();
        }
        let quarter = (enchantable.value >> 2) as u32;
        let mut power = levels + random.below(quarter + 1) as i32 + random.below(quarter + 1) as i32 + 1;
        let modifier = 1.0 + (random.unit() * MODIFIER_SPREAD - MODIFIER_OFFSET);
        power = (power as f32 * modifier + 0.5) as i32;
        if power < 2 {
            power = 1;
        }
        let mut candidates = self.available(slot, power, treasure);
        let count = candidates.len();
        let mut chosen: Vec<Candidate> = Vec::new();
        if candidates.is_empty() {
            return Vec::new();
        }
        Self::take(&mut candidates, &mut chosen, random);
        let mut taken = 1;
        while random.below(EXTRA_PICK_DIVISOR) as i32 <= power && taken < count && !candidates.is_empty() {
            Self::take(&mut candidates, &mut chosen, random);
            taken += 1;
            power = (4 * power) / 5 + 1;
        }
        chosen.into_iter().map(|(enchantment, level)| (enchantment.id, level)).collect()
    }

    fn take<'a>(candidates: &mut Vec<Candidate<'a>>, chosen: &mut Vec<Candidate<'a>>, random: &mut impl EnchantRandom) {
        let total: u32 = candidates.iter().map(|(enchantment, _)| enchantment.weight()).sum();
        let mut remaining = i64::from(random.below(total));
        let index = candidates
            .iter()
            .position(|(enchantment, _)| {
                remaining -= i64::from(enchantment.weight());
                remaining < 0
            })
            .unwrap_or(candidates.len() - 1);
        let picked = candidates.remove(index);
        if chosen.iter().all(|(existing, _)| picked.0.is_compatible_with(existing)) {
            chosen.push(picked);
        }
    }

    pub fn randomly_enchant(&self, item: &str, levels: i32, treasure: bool, random: &mut impl EnchantRandom) -> Option<Enchanted> {
        let enchantments = self.select(item, levels, treasure, random);
        if enchantments.is_empty() {
            return None;
        }
        let item = self.items.get(item).and_then(|enchantable| enchantable.becomes.clone());
        Some(Enchanted { item, enchantments })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scripted {
        units: Vec<f32>,
        belows: Vec<u32>,
    }

    impl EnchantRandom for Scripted {
        fn unit(&mut self) -> f32 {
            self.units.remove(0)
        }

        fn below(&mut self, bound: u32) -> u32 {
            self.belows.remove(0).min(bound.saturating_sub(1))
        }
    }

    fn enchantment(id: u16, frequency: u32, group: u32, per_level: i32, base: i32, max_level: u16, primary: u32) -> Enchantment {
        Enchantment {
            id,
            name: format!("e{id}"),
            frequency,
            group,
            min_cost: Cost { per_level, base },
            max_level,
            treasure: false,
            discoverable: true,
            enabled: true,
            primary,
            secondary: 0,
            activation: 0,
            incompatible: Vec::new(),
        }
    }

    fn table() -> Enchantments {
        Enchantments {
            slots: HashMap::from([("bow".into(), 0x20), ("all".into(), u32::MAX)]),
            items: HashMap::from([
                (
                    "bow".into(),
                    EnchantableItem {
                        slot: "bow".into(),
                        value: 1,
                        becomes: None,
                    },
                ),
                (
                    "book".into(),
                    EnchantableItem {
                        slot: "all".into(),
                        value: 1,
                        becomes: Some("enchanted_book".into()),
                    },
                ),
            ]),
            enchantments: vec![
                enchantment(19, 30, 0, 10, -9, 5, 0x20),
                enchantment(20, 3, 0, 20, -8, 2, 0x20),
                enchantment(9, 30, 1, 11, -10, 5, 0x10),
                Enchantment {
                    treasure: true,
                    ..enchantment(26, 3, 5, 25, 0, 1, 0xffff)
                },
            ],
        }
    }

    #[test]
    fn the_highest_level_whose_min_cost_fits_is_offered() {
        let enchantment = enchantment(19, 30, 0, 10, -9, 5, 0x20);
        assert_eq!(enchantment.best_level_for(1), Some(1));
        assert_eq!(enchantment.best_level_for(30), Some(3));
        assert_eq!(enchantment.best_level_for(100), Some(5));
        assert_eq!(enchantment.best_level_for(0), None);
    }

    #[test]
    fn frequency_maps_to_the_vanilla_weights() {
        let weights: Vec<u32> = [1, 3, 10, 30].iter().map(|frequency| enchantment(0, *frequency, 0, 1, 0, 1, 1).weight()).collect();
        assert_eq!(weights, vec![1, 2, 5, 10]);
    }

    #[test]
    fn the_slot_mask_filters_and_treasure_needs_the_flag() {
        let table = table();
        let ids = |slot: u32, treasure: bool| table.available(slot, 40, treasure).iter().map(|(enchantment, _)| enchantment.id).collect::<Vec<_>>();
        assert_eq!(ids(0x20, false), vec![19, 20]);
        assert_eq!(ids(u32::MAX, false), vec![19, 20, 9]);
        assert_eq!(ids(u32::MAX, true), vec![19, 20, 9, 26]);
    }

    #[test]
    fn the_power_is_levels_plus_two_draws_scaled_and_the_pick_walks_the_weights() {
        let table = table();
        let mut random = Scripted {
            units: vec![0.5],
            belows: vec![0, 0, 0, 49],
        };
        assert_eq!(table.select("bow", 30, false, &mut random), vec![(19, 4)]);
    }

    #[test]
    fn further_picks_continue_while_the_roll_is_within_the_power() {
        let table = table();
        let mut random = Scripted {
            units: vec![0.5],
            belows: vec![0, 0, 0, 10, 0, 49],
        };
        let result = table.select("bow", 30, false, &mut random);
        assert_eq!(result.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![19, 20]);
    }

    #[test]
    fn items_without_an_enchantable_entry_get_nothing() {
        let table = table();
        let mut random = Scripted { units: vec![], belows: vec![] };
        assert!(table.select("stick", 30, false, &mut random).is_empty());
    }

    #[test]
    fn incompatible_picks_are_dropped_silently() {
        let mut table = table();
        table.enchantments[1].incompatible = vec![19];
        let mut random = Scripted {
            units: vec![0.5],
            belows: vec![0, 0, 0, 10, 0, 49],
        };
        assert_eq!(table.select("bow", 30, false, &mut random), vec![(19, 4)]);
    }

    #[test]
    fn books_turn_into_enchanted_books_only_when_something_applied() {
        let table = table();
        let mut random = Scripted {
            units: vec![0.5],
            belows: vec![0, 0, 0, 49],
        };
        let enchanted = table.randomly_enchant("book", 30, false, &mut random).unwrap();
        assert_eq!(enchanted.item.as_deref(), Some("enchanted_book"));
        let mut random = Scripted {
            units: vec![0.5],
            belows: vec![0, 0, 0, 49],
        };
        assert_eq!(table.randomly_enchant("bow", 30, false, &mut random).unwrap().item, None);
    }
}
