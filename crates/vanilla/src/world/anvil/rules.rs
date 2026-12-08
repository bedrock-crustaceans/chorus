use crate::item::item_stack::ItemStack;
use crate::loot::LootTables;
use crate::registry::item_registry::ItemRegistry;

const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";
const SPEAR_TAG: &str = "minecraft:is_spear";
const MAX_LEVEL_COST: i32 = 39;
const RENAME_COST: i32 = 1;
const MERGE_COST: i32 = 2;
const STACK_ENCHANT_COST: i32 = 40;
const MERGE_BONUS_PERCENT: i32 = 12;
const SPEAR_MERGE_BONUS_PERCENT: i32 = 7;
const REPAIR_DIVISOR: i32 = 4;

#[derive(Clone, Copy)]
pub struct AnvilInputs<'a> {
    pub base: &'a ItemStack,
    pub material: Option<&'a ItemStack>,
    pub rename: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct AnvilContext<'a> {
    pub items: &'a ItemRegistry,
    pub tables: &'a LootTables,
    pub creative: bool,
    pub player_level: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnvilOutcome {
    pub output: ItemStack,
    pub base_consume: u16,
    pub material_consume: u16,
    pub total_cost: i32,
}

struct Step {
    cost: i32,
    material_consume: u16,
}

pub fn anvil_result(inputs: AnvilInputs, context: &AnvilContext) -> Option<AnvilOutcome> {
    let AnvilInputs { base, rename, .. } = inputs;
    let material = inputs.material.filter(|material| !material.is_empty());
    if base.is_empty() {
        return None;
    }

    let mut result = base.clone();
    let mut cost = 0;
    let mut material_consume = 0;
    if let Some(material) = material {
        let step = combine(&mut result, base, material, context)?;
        cost = step.cost;
        material_consume = step.material_consume;
        if cost <= 0 {
            return None;
        }
    }

    let renamed = apply_rename(&mut result, base, rename);
    if renamed {
        cost += RENAME_COST;
    }
    if material.is_none() && cost < 1 {
        return None;
    }

    let base_repair_cost = repair_cost(base);
    let material_repair_cost = material.map_or(0, repair_cost);
    let mut total = cost + base_repair_cost + material_repair_cost;
    let rename_only = material.is_none() && renamed;
    if rename_only {
        total = total.min(MAX_LEVEL_COST);
    } else if total > MAX_LEVEL_COST && !context.creative {
        return None;
    }
    if !context.creative && context.player_level < total {
        return None;
    }

    if !rename_only {
        let next = base_repair_cost.max(material_repair_cost).saturating_mul(2).saturating_add(1);
        result.edit_data(|data| data.repair_cost = next);
    }

    Some(AnvilOutcome {
        output: result,
        base_consume: base.count,
        material_consume,
        total_cost: if context.creative { 0 } else { total },
    })
}

fn combine(result: &mut ItemStack, base: &ItemStack, material: &ItemStack, context: &AnvilContext) -> Option<Step> {
    let items = context.items;
    let max = items.max_durability(base.id);
    let same_item = base.id == material.id;
    let repairs = items.repair_materials(base.id).contains(&material.id);
    let book = items.identifier(material.id) == Some(ENCHANTED_BOOK);

    if items.has_tag(base.id, SPEAR_TAG) && (repairs || same_item) {
        let (cost, units) = repair_spear(result, material, max?, same_item);
        let enchant_cost = combine_enchants(result, base, material, book, context);
        return Some(Step {
            cost: cost + enchant_cost.max(0),
            material_consume: units.max(1),
        });
    }
    if repairs {
        let units = repair_native(result, material, max?)?;
        return Some(Step {
            cost: i32::from(units),
            material_consume: units,
        });
    }
    if !book && !(same_item && max.is_some()) {
        return None;
    }

    let mut cost = 0;
    if same_item && let Some(max) = max {
        let damage = base.damage() + material.damage() - max - max * MERGE_BONUS_PERCENT / 100;
        if damage.max(0) < base.damage() {
            result.edit_data(|data| data.damage = damage.max(0));
        }
        cost += MERGE_COST;
    }
    cost += combine_enchants(result, base, material, book, context).max(0);
    Some(Step {
        cost,
        material_consume: result.count.min(material.count),
    })
}

fn repair_units(damage: i32, amount: i32, available: u16) -> (i32, u16) {
    let mut damage = damage;
    let mut units = 0;
    while units < available {
        let step = damage.min(amount);
        if step < 1 {
            break;
        }
        damage -= step;
        units += 1;
    }
    (damage, units)
}

fn repair_native(result: &mut ItemStack, material: &ItemStack, max: i32) -> Option<u16> {
    let damage = result.damage();
    if damage <= 0 {
        return None;
    }
    let (damage, units) = repair_units(damage, max / REPAIR_DIVISOR, material.count);
    result.edit_data(|data| data.damage = damage);
    Some(units)
}

fn repair_spear(result: &mut ItemStack, material: &ItemStack, max: i32, same_item: bool) -> (i32, u16) {
    let amount = if same_item { max - material.damage() } else { max / REPAIR_DIVISOR };
    let (mut damage, units) = repair_units(result.damage(), amount, material.count);
    if same_item {
        damage -= damage.min(max * SPEAR_MERGE_BONUS_PERCENT / 100);
    }
    result.edit_data(|data| data.damage = damage);
    let cost = i32::from(units);
    (if same_item { cost << 1 } else { cost }, units)
}

fn combine_enchants(result: &mut ItemStack, base: &ItemStack, material: &ItemStack, book: bool, context: &AnvilContext) -> i32 {
    let offered = enchantments_of(material);
    if offered.is_empty() {
        return 0;
    }

    let tables = &context.tables.enchantments;
    let items = context.items;
    let identifier = items.identifier(result.id).unwrap_or_default();
    let slot = if identifier == ENCHANTED_BOOK {
        u32::MAX
    } else {
        tables.items.get(identifier).and_then(|enchantable| tables.slots.get(&enchantable.slot)).copied().unwrap_or(0)
    };
    let before = enchantments_of(base);
    let (merged, applied) = tables.merge(before, offered, slot);
    if !applied {
        return 0;
    }

    let cost = tables.total_value(&merged, book) - tables.total_value(before, book);
    let becomes = tables.items.get(identifier).and_then(|enchantable| enchantable.becomes.as_deref()).and_then(|name| items.get(name));
    if let Some(id) = becomes {
        result.id = id;
        result.meta = 0;
        result.block_runtime_id = items.block_runtime_id(id).unwrap_or(0);
    }
    result.edit_data(|data| data.enchantments = merged);
    if cost > 0 && base.count >= 2 { STACK_ENCHANT_COST } else { cost }
}

fn apply_rename(result: &mut ItemStack, base: &ItemStack, rename: Option<&str>) -> bool {
    let current = base.data.as_ref().and_then(|data| data.custom_name.as_deref());
    match rename {
        Some(text) if !text.is_empty() && Some(text) != current => {
            result.edit_data(|data| data.custom_name = Some(text.to_owned()));
            true
        }
        Some("") if current.is_some() => {
            result.edit_data(|data| data.custom_name = None);
            true
        }
        _ => false,
    }
}

fn enchantments_of(stack: &ItemStack) -> &[(u16, u16)] {
    stack.data.as_ref().map_or(&[], |data| &data.enchantments)
}

fn repair_cost(stack: &ItemStack) -> i32 {
    stack.data.as_ref().map_or(0, |data| data.repair_cost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loot::vanilla::vanilla_loot_tables;

    const SHARPNESS: u16 = 9;
    const UNBREAKING: u16 = 17;

    struct Fixture {
        items: ItemRegistry,
        tables: LootTables,
    }

    fn fixture() -> Fixture {
        Fixture {
            items: ItemRegistry::vanilla(),
            tables: vanilla_loot_tables(),
        }
    }

    impl Fixture {
        fn stack(&self, identifier: &str, count: u16) -> ItemStack {
            ItemStack {
                id: self.items.get(identifier).expect("item exists"),
                count,
                ..ItemStack::default()
            }
        }

        fn damaged(&self, identifier: &str, damage: i32) -> ItemStack {
            let mut stack = self.stack(identifier, 1);
            stack.edit_data(|data| data.damage = damage);
            stack
        }

        fn book(&self, enchantments: &[(u16, u16)]) -> ItemStack {
            let mut stack = self.stack("minecraft:enchanted_book", 1);
            stack.edit_data(|data| data.enchantments = enchantments.to_vec());
            stack
        }

        fn run(&self, base: &ItemStack, material: Option<&ItemStack>, rename: Option<&str>, creative: bool, player_level: i32) -> Option<AnvilOutcome> {
            let context = AnvilContext {
                items: &self.items,
                tables: &self.tables,
                creative,
                player_level,
            };
            anvil_result(AnvilInputs { base, material, rename }, &context)
        }

        fn survival(&self, base: &ItemStack, material: Option<&ItemStack>, rename: Option<&str>) -> Option<AnvilOutcome> {
            self.run(base, material, rename, false, 100)
        }
    }

    fn with_repair_cost(mut stack: ItemStack, cost: i32) -> ItemStack {
        stack.edit_data(|data| data.repair_cost = cost);
        stack
    }

    fn named(mut stack: ItemStack, name: &str) -> ItemStack {
        stack.edit_data(|data| data.custom_name = Some(name.to_owned()));
        stack
    }

    #[test]
    fn an_undamaged_item_gains_nothing_from_its_repair_material() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:iron_sword", 1);
        let ingot = fixture.stack("minecraft:iron_ingot", 4);
        assert_eq!(fixture.survival(&sword, Some(&ingot), None), None);
    }

    #[test]
    fn one_ingot_repairs_a_quarter_of_the_durability() {
        let fixture = fixture();
        let sword = fixture.damaged("minecraft:iron_sword", 100);
        let ingot = fixture.stack("minecraft:iron_ingot", 1);
        let outcome = fixture.survival(&sword, Some(&ingot), None).unwrap();
        assert_eq!(outcome.output.damage(), 38);
        assert_eq!((outcome.base_consume, outcome.material_consume, outcome.total_cost), (1, 1, 1));
    }

    #[test]
    fn repairing_consumes_only_the_ingots_it_needs() {
        let fixture = fixture();
        let sword = fixture.damaged("minecraft:iron_sword", 100);
        let ingots = fixture.stack("minecraft:iron_ingot", 3);
        let outcome = fixture.survival(&sword, Some(&ingots), None).unwrap();
        assert_eq!(outcome.output.damage(), 0);
        assert_eq!((outcome.material_consume, outcome.total_cost), (2, 2));
    }

    #[test]
    fn an_item_is_only_repaired_by_its_own_material() {
        let fixture = fixture();
        let sword = fixture.damaged("minecraft:iron_sword", 100);
        assert_eq!(fixture.survival(&sword, Some(&fixture.stack("minecraft:gold_ingot", 1)), None), None);
        assert_eq!(fixture.survival(&sword, Some(&fixture.stack("minecraft:stick", 1)), None), None);
    }

    #[test]
    fn merging_two_damaged_items_adds_their_durability_and_a_bonus() {
        let fixture = fixture();
        let first = fixture.damaged("minecraft:iron_sword", 200);
        let second = fixture.damaged("minecraft:iron_sword", 200);
        let outcome = fixture.survival(&first, Some(&second), None).unwrap();
        assert_eq!(outcome.output.damage(), 120);
        assert_eq!((outcome.material_consume, outcome.total_cost), (1, 2));
    }

    #[test]
    fn merged_damage_is_clamped_at_zero() {
        let fixture = fixture();
        let first = fixture.damaged("minecraft:iron_sword", 100);
        let second = fixture.damaged("minecraft:iron_sword", 100);
        let outcome = fixture.survival(&first, Some(&second), None).unwrap();
        assert_eq!(outcome.output.damage(), 0);
        assert_eq!(outcome.total_cost, 2);
    }

    #[test]
    fn two_spears_merge_by_remaining_durability_with_a_smaller_bonus_and_double_cost() {
        let fixture = fixture();
        let first = fixture.damaged("minecraft:iron_spear", 200);
        let second = fixture.damaged("minecraft:iron_spear", 100);
        let outcome = fixture.survival(&first, Some(&second), None).unwrap();
        assert_eq!(outcome.output.damage(), 33);
        assert_eq!((outcome.material_consume, outcome.total_cost), (1, 2));
    }

    #[test]
    fn a_spear_is_repaired_by_ingots_like_other_tools() {
        let fixture = fixture();
        let spear = fixture.damaged("minecraft:iron_spear", 100);
        let ingots = fixture.stack("minecraft:iron_ingot", 3);
        let outcome = fixture.survival(&spear, Some(&ingots), None).unwrap();
        assert_eq!(outcome.output.damage(), 0);
        assert_eq!((outcome.material_consume, outcome.total_cost), (2, 2));
    }

    #[test]
    fn an_enchanted_book_costs_the_weighted_level_increase() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:diamond_sword", 1);
        let book = fixture.book(&[(SHARPNESS, 3)]);
        let outcome = fixture.survival(&sword, Some(&book), None).unwrap();
        assert_eq!(outcome.output.enchantment_level(SHARPNESS), 3);
        assert_eq!((outcome.base_consume, outcome.material_consume, outcome.total_cost), (1, 1, 3));
        assert_eq!(outcome.output.data.as_ref().unwrap().repair_cost, 1);
    }

    #[test]
    fn enchantments_taken_from_an_item_cost_more_than_from_a_book() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:diamond_sword", 1);
        let book = fixture.book(&[(UNBREAKING, 3)]);
        assert_eq!(fixture.survival(&sword, Some(&book), None).unwrap().total_cost, 3);
        let mut donor = fixture.stack("minecraft:diamond_sword", 1);
        donor.edit_data(|data| data.enchantments = vec![(UNBREAKING, 3)]);
        assert_eq!(fixture.survival(&sword, Some(&donor), None).unwrap().total_cost, 2 + 6);
    }

    #[test]
    fn a_book_with_nothing_applicable_gives_no_result() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:diamond_sword", 1);
        let book = fixture.book(&[(19, 3)]);
        assert_eq!(fixture.survival(&sword, Some(&book), None), None);
    }

    #[test]
    fn two_enchanted_books_merge_into_a_book() {
        let fixture = fixture();
        let first = fixture.book(&[(SHARPNESS, 2)]);
        let second = fixture.book(&[(SHARPNESS, 2)]);
        let outcome = fixture.survival(&first, Some(&second), None).unwrap();
        assert_eq!(fixture.items.identifier(outcome.output.id), Some("minecraft:enchanted_book"));
        assert_eq!(outcome.output.enchantment_level(SHARPNESS), 3);
        assert_eq!(outcome.total_cost, 1);
    }

    #[test]
    fn a_plain_book_becomes_an_enchanted_book() {
        let fixture = fixture();
        let book = fixture.stack("minecraft:book", 1);
        let enchanted = fixture.book(&[(SHARPNESS, 1)]);
        let outcome = fixture.survival(&book, Some(&enchanted), None).unwrap();
        assert_eq!(fixture.items.identifier(outcome.output.id), Some("minecraft:enchanted_book"));
        assert_eq!(outcome.output.enchantment_level(SHARPNESS), 1);
    }

    #[test]
    fn enchanting_a_stack_of_books_costs_forty_levels() {
        let fixture = fixture();
        let books = fixture.stack("minecraft:book", 2);
        let enchanted = fixture.book(&[(SHARPNESS, 1)]);
        assert_eq!(fixture.survival(&books, Some(&enchanted), None), None);
        let outcome = fixture.run(&books, Some(&enchanted), None, true, 0).unwrap();
        assert_eq!((outcome.base_consume, outcome.material_consume, outcome.total_cost), (2, 1, 0));
    }

    #[test]
    fn a_total_above_thirty_nine_is_too_expensive_except_in_creative() {
        let fixture = fixture();
        let sword = with_repair_cost(fixture.stack("minecraft:diamond_sword", 1), 63);
        let book = fixture.book(&[(SHARPNESS, 3)]);
        assert_eq!(fixture.survival(&sword, Some(&book), None), None);
        let outcome = fixture.run(&sword, Some(&book), None, true, 0).unwrap();
        assert_eq!(outcome.total_cost, 0);
        assert_eq!(outcome.output.enchantment_level(SHARPNESS), 3);
    }

    #[test]
    fn the_player_needs_at_least_the_total_in_levels() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:diamond_sword", 1);
        let book = fixture.book(&[(SHARPNESS, 3)]);
        assert_eq!(fixture.run(&sword, Some(&book), None, false, 2), None);
        assert_eq!(fixture.run(&sword, Some(&book), None, false, 3).unwrap().total_cost, 3);
    }

    #[test]
    fn renaming_costs_one_level_and_leaves_the_repair_cost() {
        let fixture = fixture();
        let sword = with_repair_cost(fixture.stack("minecraft:diamond_sword", 1), 7);
        let outcome = fixture.survival(&sword, None, Some("Excalibur")).unwrap();
        assert_eq!(outcome.output.data.as_ref().unwrap().custom_name.as_deref(), Some("Excalibur"));
        assert_eq!(outcome.output.data.as_ref().unwrap().repair_cost, 7);
        assert_eq!((outcome.base_consume, outcome.material_consume), (1, 0));
        assert_eq!(outcome.total_cost, 8);
    }

    #[test]
    fn a_rename_only_total_is_capped_at_thirty_nine() {
        let fixture = fixture();
        let sword = with_repair_cost(fixture.stack("minecraft:diamond_sword", 1), 60);
        assert_eq!(fixture.run(&sword, None, Some("Name"), false, 38), None);
        let outcome = fixture.run(&sword, None, Some("Name"), false, 39).unwrap();
        assert_eq!(outcome.total_cost, 39);
        assert_eq!(outcome.output.data.as_ref().unwrap().repair_cost, 60);
    }

    #[test]
    fn an_empty_name_resets_the_custom_name() {
        let fixture = fixture();
        let sword = named(fixture.stack("minecraft:diamond_sword", 1), "Excalibur");
        let outcome = fixture.survival(&sword, None, Some("")).unwrap();
        assert_eq!(outcome.output.data, None);
        assert_eq!(outcome.total_cost, 1);
        assert_eq!(fixture.survival(&fixture.stack("minecraft:diamond_sword", 1), None, Some("")), None);
    }

    #[test]
    fn the_same_name_or_no_change_gives_no_result() {
        let fixture = fixture();
        let sword = named(fixture.stack("minecraft:diamond_sword", 1), "Excalibur");
        assert_eq!(fixture.survival(&sword, None, Some("Excalibur")), None);
        assert_eq!(fixture.survival(&sword, None, None), None);
    }

    #[test]
    fn a_rename_is_added_to_the_cost_of_the_material() {
        let fixture = fixture();
        let sword = fixture.damaged("minecraft:iron_sword", 100);
        let ingot = fixture.stack("minecraft:iron_ingot", 1);
        let outcome = fixture.survival(&sword, Some(&ingot), Some("Fixed")).unwrap();
        assert_eq!(outcome.total_cost, 2);
        assert_eq!(outcome.output.data.as_ref().unwrap().repair_cost, 1);
        assert_eq!(outcome.output.data.as_ref().unwrap().custom_name.as_deref(), Some("Fixed"));
    }

    #[test]
    fn a_rename_alone_does_not_rescue_a_useless_material() {
        let fixture = fixture();
        let sword = fixture.stack("minecraft:iron_sword", 1);
        let ingot = fixture.stack("minecraft:iron_ingot", 1);
        assert_eq!(fixture.survival(&sword, Some(&ingot), Some("Name")), None);
    }

    #[test]
    fn the_repair_cost_doubles_with_each_work() {
        let fixture = fixture();
        let ingot = fixture.stack("minecraft:iron_ingot", 1);
        let mut sword = fixture.damaged("minecraft:iron_sword", 240);
        let mut costs = Vec::new();
        for _ in 0..4 {
            sword = fixture.survival(&sword, Some(&ingot), None).unwrap().output;
            costs.push(sword.data.as_ref().unwrap().repair_cost);
        }
        assert_eq!(costs, vec![1, 3, 7, 15]);
    }

    #[test]
    fn the_material_repair_cost_counts_in_the_total_and_the_maximum() {
        let fixture = fixture();
        let sword = with_repair_cost(fixture.stack("minecraft:diamond_sword", 1), 3);
        let book = with_repair_cost(fixture.book(&[(SHARPNESS, 2)]), 7);
        let outcome = fixture.survival(&sword, Some(&book), None).unwrap();
        assert_eq!(outcome.total_cost, 2 + 3 + 7);
        assert_eq!(outcome.output.data.as_ref().unwrap().repair_cost, 15);
    }

    #[test]
    fn nothing_without_a_base_or_a_change() {
        let fixture = fixture();
        assert_eq!(fixture.survival(&ItemStack::air(), None, Some("Name")), None);
        assert_eq!(fixture.survival(&fixture.stack("minecraft:diamond_sword", 1), None, None), None);
    }
}
