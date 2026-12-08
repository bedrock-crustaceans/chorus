use super::names::random_name;
use crate::actor::ai::AiRng;
use crate::loot::enchanting::{EnchantRandom, Enchantments};

pub const OPTION_COUNT: usize = 3;
pub const MAX_SHELVES: u32 = 15;

const BASE_ROLL: u32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct EnchantOption {
    pub cost: i32,
    pub enchants: Vec<(u16, u16)>,
    pub name: String,
}

pub fn enchant_costs(random: &mut impl EnchantRandom, shelves: u32) -> [i32; OPTION_COUNT] {
    let shelves = shelves.min(MAX_SHELVES) as i32;
    let base = random.below(BASE_ROLL) as i32;
    let total = base + (shelves >> 1) + random.below(shelves as u32 + 1) as i32 + 1;
    [(total / 3).max(1), (total * 2) / 3 + 1, total.max(shelves * 2)]
}

pub fn enchant_options(enchantments: &Enchantments, item: &str, seed: u32, shelves: u32) -> Vec<EnchantOption> {
    if enchantments.items.get(item).is_none_or(|enchantable| enchantable.value < 1) {
        return Vec::new();
    }
    let mut random = AiRng::new(u64::from(seed));
    enchant_costs(&mut random, shelves)
        .into_iter()
        .map(|cost| {
            let enchants = enchantments.select(item, cost, false, &mut random);
            let name = random_name(&mut random);
            EnchantOption { cost, enchants, name }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loot::vanilla::vanilla_loot_tables;

    struct Scripted(Vec<u32>);

    impl EnchantRandom for Scripted {
        fn unit(&mut self) -> f32 {
            0.5
        }

        fn below(&mut self, bound: u32) -> u32 {
            self.0.remove(0).min(bound - 1)
        }
    }

    #[test]
    fn costs_follow_the_roll_the_shelves_and_the_total() {
        assert_eq!(enchant_costs(&mut Scripted(vec![3, 0]), 0), [1, 3, 4]);
        assert_eq!(enchant_costs(&mut Scripted(vec![7, 15]), 15), [10, 21, 30]);
        assert_eq!(enchant_costs(&mut Scripted(vec![0, 0]), 15), [2, 6, 30]);
    }

    #[test]
    fn shelves_beyond_the_cap_count_as_the_cap() {
        assert_eq!(enchant_costs(&mut Scripted(vec![7, 15]), 40), enchant_costs(&mut Scripted(vec![7, 15]), 15));
    }

    #[test]
    fn the_first_roll_is_drawn_before_the_shelf_roll() {
        let mut random = Scripted(vec![5, 2]);
        enchant_costs(&mut random, 4);
        assert!(random.0.is_empty());
        assert_eq!(enchant_costs(&mut Scripted(vec![5, 2]), 4), [3, 7, 10]);
    }

    #[test]
    fn costs_stay_in_range_for_every_shelf_count() {
        let mut random = AiRng::new(3);
        for shelves in 0..=20 {
            for _ in 0..50 {
                let [low, middle, high] = enchant_costs(&mut random, shelves);
                let capped = shelves.min(MAX_SHELVES) as i32;
                assert!(low >= 1 && low <= middle, "{low} {middle} {high}");
                assert!(high >= 2 * capped && high >= middle);
                assert!(high <= (8 + (capped >> 1) + capped).max(2 * capped));
            }
        }
    }

    #[test]
    fn options_are_a_pure_function_of_the_seed_the_item_and_the_shelves() {
        let enchantments = vanilla_loot_tables().enchantments;
        let first = enchant_options(&enchantments, "minecraft:diamond_sword", 1234, 15);
        assert_eq!(first, enchant_options(&enchantments, "minecraft:diamond_sword", 1234, 15));
        assert_eq!(first.len(), OPTION_COUNT);
        assert_ne!(first, enchant_options(&enchantments, "minecraft:diamond_sword", 1235, 15));
    }

    #[test]
    fn each_option_carries_its_cost_a_name_and_enchantments_that_fit_the_item() {
        let enchantments = vanilla_loot_tables().enchantments;
        let options = enchant_options(&enchantments, "minecraft:diamond_sword", 99, 15);
        assert!(options.iter().all(|option| !option.enchants.is_empty() && !option.name.is_empty()));
        let sword_enchants = [9, 10, 11, 12, 13, 14, 17];
        assert!(options.iter().flat_map(|option| &option.enchants).all(|(id, _)| sword_enchants.contains(id)));
    }

    #[test]
    fn items_that_cannot_be_enchanted_have_no_options() {
        let enchantments = vanilla_loot_tables().enchantments;
        assert!(enchant_options(&enchantments, "minecraft:stick", 1, 15).is_empty());
        assert!(enchant_options(&enchantments, "minecraft:elytra", 1, 15).is_empty());
    }
}
