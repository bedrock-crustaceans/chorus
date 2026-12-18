use crate::item_stack::ItemStack;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct SmeltingFile {
    recipes: Vec<RecipeEntry>,
    fuels: Vec<FuelEntry>,
    #[serde(default)]
    experience: HashMap<String, f32>,
}

#[derive(Deserialize)]
struct RecipeEntry {
    group: SmeltGroup,
    input: String,
    output: String,
}

#[derive(Deserialize)]
struct FuelEntry {
    item: String,
    ticks: u32,
    remainder: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmeltGroup {
    Ore,
    Food,
    Misc,
}

impl SmeltGroup {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ore => "ore",
            Self::Food => "food",
            Self::Misc => "misc",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmeltingRecipe {
    pub group: SmeltGroup,
    pub output: ItemStack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fuel {
    pub ticks: u32,
    pub remainder: Option<ItemStack>,
}

#[derive(Clone, Debug, Default)]
pub struct SmeltingTable {
    recipes: HashMap<i16, SmeltingRecipe>,
    fuels: HashMap<i16, Fuel>,
    experience: HashMap<i16, f32>,
}

impl SmeltingTable {
    pub fn insert_recipe(&mut self, input: i16, recipe: SmeltingRecipe) {
        self.recipes.insert(input, recipe);
    }

    pub fn insert_fuel(&mut self, item: i16, fuel: Fuel) {
        self.fuels.insert(item, fuel);
    }

    pub fn recipe(&self, input: i16) -> Option<&SmeltingRecipe> {
        self.recipes.get(&input)
    }

    pub fn fuel(&self, item: i16) -> Option<&Fuel> {
        self.fuels.get(&item)
    }

    pub fn experience(&self, output: i16) -> f32 {
        self.experience.get(&output).copied().unwrap_or(0.0)
    }

    pub fn recipe_count(&self) -> usize {
        self.recipes.len()
    }

    pub fn fuel_count(&self) -> usize {
        self.fuels.len()
    }

    pub(crate) fn parse(source: &str, resolve: &dyn Fn(&str) -> Option<i16>, output: &dyn Fn(i16, u16) -> ItemStack) -> Result<(Self, usize), serde_json::Error> {
        let file: SmeltingFile = serde_json::from_str(source)?;
        let mut table = Self::default();
        let mut skipped = 0;

        for entry in file.recipes {
            match (resolve(&entry.input), resolve(&entry.output)) {
                (Some(input), Some(result)) => table.insert_recipe(
                    input,
                    SmeltingRecipe {
                        group: entry.group,
                        output: output(result, 1),
                    },
                ),
                _ => skipped += 1,
            }
        }

        for entry in file.fuels {
            let remainder = entry.remainder.as_deref().map(|name| resolve(name).map(|id| output(id, 1)));
            match (resolve(&entry.item), remainder) {
                (Some(item), None) => table.insert_fuel(item, Fuel { ticks: entry.ticks, remainder: None }),
                (Some(item), Some(Some(remainder))) => table.insert_fuel(
                    item,
                    Fuel {
                        ticks: entry.ticks,
                        remainder: Some(remainder),
                    },
                ),
                _ => skipped += 1,
            }
        }

        table.experience = file.experience.iter().filter_map(|(name, multiplier)| Some((resolve(name)?, *multiplier))).collect();

        Ok((table, skipped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(name: &str) -> Option<i16> {
        match name {
            "a" => Some(1),
            "b" => Some(2),
            "fuel" => Some(3),
            "empty" => Some(4),
            _ => None,
        }
    }

    fn output(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    #[test]
    fn recipes_and_fuels_resolve_and_unknown_items_are_skipped() {
        let source = r#"{
            "recipes": [
                {"group": "ore", "input": "a", "output": "b"},
                {"group": "food", "input": "a", "output": "missing"}
            ],
            "fuels": [
                {"item": "fuel", "ticks": 100, "remainder": "empty"},
                {"item": "b", "ticks": 50},
                {"item": "missing", "ticks": 50},
                {"item": "a", "ticks": 50, "remainder": "missing"}
            ],
            "experience": {"b": 0.7, "missing": 1.0}
        }"#;

        let (table, skipped) = SmeltingTable::parse(source, &resolve, &output).unwrap();

        assert_eq!(skipped, 3);
        assert_eq!(table.recipe(1).map(|recipe| (recipe.group, recipe.output.id)), Some((SmeltGroup::Ore, 2)));
        assert_eq!(table.fuel(3).and_then(|fuel| fuel.remainder.as_ref()).map(|stack| stack.id), Some(4));
        assert_eq!(table.fuel(2).map(|fuel| fuel.ticks), Some(50));
        assert_eq!(table.recipe_count(), 1);
        assert_eq!(table.fuel_count(), 2);
        assert_eq!(table.experience(2), 0.7);
        assert_eq!(table.experience(1), 0.0);
    }
}
