use crate::item_data::enchantment;
use crate::item_stack::ItemStack;
use std::collections::HashMap;

pub(crate) fn parse_durability(source: &str, resolve: &dyn Fn(&str) -> Option<i16>) -> Result<HashMap<i16, i32>, serde_json::Error> {
    let entries: HashMap<String, i32> = serde_json::from_str(source)?;
    Ok(entries.into_iter().filter_map(|(name, durability)| Some((resolve(&name)?, durability))).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    Unchanged,
    Worn,
    Broken,
}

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
