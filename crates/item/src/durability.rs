use crate::item_data::enchantment;
use crate::item_stack::ItemStack;

const TOOL_MATERIALS: [(&str, i32); 7] = [
    ("wooden_", 59),
    ("stone_", 131),
    ("copper_", 190),
    ("iron_", 250),
    ("golden_", 32),
    ("diamond_", 1561),
    ("netherite_", 2031),
];
const TOOL_KINDS: [&str; 5] = ["sword", "pickaxe", "axe", "shovel", "hoe"];

const ARMOR_BASE: [(&str, i32); 4] = [("helmet", 11), ("chestplate", 16), ("leggings", 15), ("boots", 13)];
const ARMOR_MULTIPLIERS: [(&str, i32); 7] = [
    ("leather_", 5),
    ("chainmail_", 15),
    ("iron_", 15),
    ("golden_", 7),
    ("diamond_", 33),
    ("netherite_", 37),
    ("copper_", 11),
];

const FIXED: [(&str, i32); 13] = [
    ("crossbow", 465),
    ("mace", 500),
    ("carrot_on_a_stick", 25),
    ("warped_fungus_on_a_stick", 100),
    ("brush", 64),
    ("shears", 238),
    ("bow", 384),
    ("flint_and_steel", 64),
    ("fishing_rod", 64),
    ("turtle_helmet", 275),
    ("elytra", 432),
    ("shield", 336),
    ("trident", 250),
];

pub fn max_durability(identifier: &str) -> Option<i32> {
    let name = identifier.strip_prefix("minecraft:")?;
    if let Some((_, durability)) = FIXED.iter().find(|(fixed, _)| *fixed == name) {
        return Some(*durability);
    }
    if let Some((durability, rest)) = TOOL_MATERIALS.iter().find_map(|(prefix, durability)| name.strip_prefix(prefix).map(|rest| (*durability, rest)))
        && TOOL_KINDS.contains(&rest)
    {
        return Some(durability);
    }
    let (multiplier, piece) = ARMOR_MULTIPLIERS.iter().find_map(|(prefix, multiplier)| name.strip_prefix(prefix).map(|rest| (*multiplier, rest)))?;
    ARMOR_BASE.iter().find(|(known, _)| *known == piece).map(|(_, base)| base * multiplier)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    Unchanged,
    Worn,
    Broken,
}

/// Adds `amount` points of damage to the stack. Every point is skipped with a chance of
/// level / (level + 1) when the stack is enchanted with Unbreaking. `roll(n)` yields a number in `0..n`.
pub fn wear(stack: &mut ItemStack, max: i32, amount: i32, roll: &mut dyn FnMut(u32) -> u32) -> Wear {
    let level = stack.enchantment_level(enchantment::UNBREAKING) as u32;
    let cost = (0..amount.max(0)).filter(|_| level == 0 || roll(level + 1) == 0).count() as i32;
    if cost == 0 {
        return Wear::Unchanged;
    }

    let damage = stack.damage().saturating_add(cost);
    if damage >= max {
        return Wear::Broken;
    }
    stack.edit_data(|data| data.damage = damage);
    Wear::Worn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack_with_unbreaking(level: u16) -> ItemStack {
        let mut stack = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        stack.edit_data(|data| data.enchant(enchantment::UNBREAKING, level));
        stack
    }

    #[test]
    fn durability_table_matches_vanilla() {
        let max = |name: &str| max_durability(&format!("minecraft:{name}"));
        assert_eq!(max("wooden_pickaxe"), Some(59));
        assert_eq!(max("stone_sword"), Some(131));
        assert_eq!(max("iron_axe"), Some(250));
        assert_eq!(max("golden_shovel"), Some(32));
        assert_eq!(max("diamond_hoe"), Some(1561));
        assert_eq!(max("netherite_sword"), Some(2031));
        assert_eq!(max("copper_pickaxe"), Some(190));
        assert_eq!(max("leather_helmet"), Some(55));
        assert_eq!(max("iron_chestplate"), Some(240));
        assert_eq!(max("diamond_leggings"), Some(495));
        assert_eq!(max("netherite_boots"), Some(481));
        assert_eq!(max("golden_helmet"), Some(77));
        assert_eq!(max("shears"), Some(238));
        assert_eq!(max("bow"), Some(384));
        assert_eq!(max("flint_and_steel"), Some(64));
        assert_eq!(max("fishing_rod"), Some(64));
        assert_eq!(max("stick"), None);
        assert_eq!(max("iron_ingot"), None);
        assert_eq!(max_durability("stone"), None);
    }

    #[test]
    fn wear_accumulates_and_breaks_at_the_maximum() {
        let mut stack = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(wear(&mut stack, 3, 1, &mut |_| 0), Wear::Worn);
        assert_eq!(stack.damage(), 1);
        assert_eq!(wear(&mut stack, 3, 1, &mut |_| 0), Wear::Worn);
        assert_eq!(wear(&mut stack, 3, 1, &mut |_| 0), Wear::Broken);
    }

    #[test]
    fn unbreaking_skips_wear_with_the_injected_roll() {
        let mut stack = stack_with_unbreaking(2);
        assert_eq!(
            wear(&mut stack, 100, 1, &mut |bound| {
                assert_eq!(bound, 3);
                1
            }),
            Wear::Unchanged
        );
        assert_eq!(stack.damage(), 0);
        assert_eq!(wear(&mut stack, 100, 1, &mut |_| 0), Wear::Worn);
        assert_eq!(stack.damage(), 1);
    }

    #[test]
    fn unbreaking_rolls_once_per_point() {
        let mut stack = stack_with_unbreaking(1);
        let mut rolls = [0, 1].into_iter();
        assert_eq!(wear(&mut stack, 100, 2, &mut |_| rolls.next().unwrap()), Wear::Worn);
        assert_eq!(stack.damage(), 1);
    }
}
