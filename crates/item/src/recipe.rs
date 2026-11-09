use crate::item_stack::ItemStack;
use bedrock::protocol::v2168::types::{CraftingItemDescriptor, CraftingRecipeIngredient, NetworkItemInstanceDescriptor, RecipeUnlockingRequirement, ShapedRecipe, ShapelessRecipe, UnlockingContext};
use chorus_core::protocol::BedrockProtocol;
use serde::Deserialize;
use std::collections::HashMap;
use uuid::Uuid;

pub const GRID_WIDTH: usize = 3;
pub const GRID_SIZE: usize = GRID_WIDTH * GRID_WIDTH;
pub const SMALL_GRID_WIDTH: usize = 2;
pub const MAX_CRAFTS: u16 = 64;

const CRAFTING_TAG: &str = "crafting_table";
const ANY_AUX: i32 = -1;

#[derive(Deserialize)]
pub(crate) struct RecipeFile {
    pub recipes: Vec<RecipeEntry>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum RecipeEntry {
    Shaped {
        pattern: Vec<String>,
        key: HashMap<String, String>,
        output: String,
        count: u16,
    },
    Shapeless {
        ingredients: Vec<String>,
        output: String,
        count: u16,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecipeShape {
    Shaped { width: usize, height: usize, cells: Vec<Option<i16>> },
    Shapeless { ingredients: Vec<i16> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub network_id: u32,
    pub shape: RecipeShape,
    pub output: ItemStack,
}

impl Recipe {
    /// Whether the grid holds exactly this recipe. The grid is `GRID_WIDTH` wide, a shaped recipe
    /// may sit anywhere in it and may be mirrored, items are compared by kind only.
    pub fn matches(&self, grid: &[ItemStack]) -> bool {
        match &self.shape {
            RecipeShape::Shaped { width, height, cells } => matches_shaped(grid, *width, *height, cells),
            RecipeShape::Shapeless { ingredients } => matches_shapeless(grid, ingredients),
        }
    }

    pub fn output_times(&self, times: u16) -> ItemStack {
        ItemStack {
            count: self.output.count.saturating_mul(times),
            ..self.output.clone()
        }
    }
}

fn matches_shaped(grid: &[ItemStack], width: usize, height: usize, cells: &[Option<i16>]) -> bool {
    let filled: Vec<usize> = (0..grid.len().min(GRID_SIZE)).filter(|slot| !grid[*slot].is_empty()).collect();
    let Some(first) = filled.first() else {
        return false;
    };

    let (mut min_row, mut max_row, mut min_col, mut max_col) = (first / GRID_WIDTH, first / GRID_WIDTH, first % GRID_WIDTH, first % GRID_WIDTH);
    for slot in &filled {
        let (row, col) = (slot / GRID_WIDTH, slot % GRID_WIDTH);
        min_row = min_row.min(row);
        max_row = max_row.max(row);
        min_col = min_col.min(col);
        max_col = max_col.max(col);
    }
    if max_row - min_row + 1 != height || max_col - min_col + 1 != width {
        return false;
    }

    let cell_at = |row: usize, col: usize| grid[(min_row + row) * GRID_WIDTH + min_col + col].id;
    let same = |mirrored: bool| {
        (0..height).all(|row| {
            (0..width).all(|col| {
                let expected = cells[row * width + if mirrored { width - 1 - col } else { col }];
                match expected {
                    Some(id) => cell_at(row, col) == id && !grid[(min_row + row) * GRID_WIDTH + min_col + col].is_empty(),
                    None => grid[(min_row + row) * GRID_WIDTH + min_col + col].is_empty(),
                }
            })
        })
    };

    same(false) || same(true)
}

fn matches_shapeless(grid: &[ItemStack], ingredients: &[i16]) -> bool {
    let mut remaining: Vec<i16> = ingredients.to_vec();
    for stack in grid.iter().take(GRID_SIZE).filter(|stack| !stack.is_empty()) {
        match remaining.iter().position(|id| *id == stack.id) {
            Some(position) => {
                remaining.swap_remove(position);
            }
            None => return false,
        }
    }

    remaining.is_empty()
}

/// Maps the client's slot number inside a crafting grid onto the shared 3x3 grid. The 2x2 grid of
/// the player inventory sits in the top left corner of it.
pub fn grid_slot(slot: usize, workbench: bool) -> Option<usize> {
    const SMALL_OFFSET: usize = 28;
    const LARGE_OFFSET: usize = 32;

    if workbench {
        let slot = slot.checked_sub(LARGE_OFFSET)?;
        return (slot < GRID_SIZE).then_some(slot);
    }

    let slot = slot.checked_sub(SMALL_OFFSET)?;
    (slot < SMALL_GRID_WIDTH * SMALL_GRID_WIDTH).then(|| slot / SMALL_GRID_WIDTH * GRID_WIDTH + slot % SMALL_GRID_WIDTH)
}

pub fn client_slot(grid_slot: usize, workbench: bool) -> usize {
    if workbench {
        return 32 + grid_slot;
    }

    28 + grid_slot / GRID_WIDTH * SMALL_GRID_WIDTH + grid_slot % GRID_WIDTH
}

pub(crate) fn parse_recipes(source: &str, resolve: &dyn Fn(&str) -> Option<i16>, output: &dyn Fn(i16, u16) -> ItemStack) -> Result<(Vec<Recipe>, usize), serde_json::Error> {
    let file: RecipeFile = serde_json::from_str(source)?;
    let mut recipes = Vec::with_capacity(file.recipes.len());
    let mut skipped = 0;

    for entry in file.recipes {
        let built = match entry {
            RecipeEntry::Shaped { pattern, key, output: result, count } => shaped(&pattern, &key, &result, count, resolve, output),
            RecipeEntry::Shapeless { ingredients, output: result, count } => shapeless(&ingredients, &result, count, resolve, output),
        };

        match built {
            Some((shape, output)) => recipes.push(Recipe {
                network_id: recipes.len() as u32 + 1,
                shape,
                output,
            }),
            None => skipped += 1,
        }
    }

    Ok((recipes, skipped))
}

fn shaped(
    pattern: &[String],
    key: &HashMap<String, String>,
    result: &str,
    count: u16,
    resolve: &dyn Fn(&str) -> Option<i16>,
    output: &dyn Fn(i16, u16) -> ItemStack,
) -> Option<(RecipeShape, ItemStack)> {
    let height = pattern.len();
    let width = pattern.first()?.chars().count();
    if height == 0 || width == 0 || height > GRID_WIDTH || width > GRID_WIDTH || pattern.iter().any(|row| row.chars().count() != width) {
        return None;
    }

    let mut cells = Vec::with_capacity(width * height);
    for symbol in pattern.iter().flat_map(|row| row.chars()) {
        cells.push(match symbol {
            ' ' => None,
            symbol => Some(resolve(key.get(&symbol.to_string())?)?),
        });
    }

    Some((RecipeShape::Shaped { width, height, cells }, output(resolve(result)?, count)))
}

fn shapeless(ingredients: &[String], result: &str, count: u16, resolve: &dyn Fn(&str) -> Option<i16>, output: &dyn Fn(i16, u16) -> ItemStack) -> Option<(RecipeShape, ItemStack)> {
    if ingredients.is_empty() || ingredients.len() > GRID_SIZE {
        return None;
    }

    let ids = ingredients.iter().map(|name| resolve(name)).collect::<Option<Vec<_>>>()?;
    Some((RecipeShape::Shapeless { ingredients: ids }, output(resolve(result)?, count)))
}

pub(crate) fn crafting_packet(recipes: &[Recipe], name_of: &dyn Fn(i16) -> Option<String>) -> bedrock::protocol::v2168::packets::CraftingDataPacket<BedrockProtocol> {
    let mut shaped_recipes = Vec::new();
    let mut shapeless_recipes = Vec::new();

    for recipe in recipes {
        let ingredient = |id: Option<i16>| CraftingRecipeIngredient {
            descriptor: match id.and_then(name_of) {
                Some(item_id) => CraftingItemDescriptor::Name { item_id, aux_value: ANY_AUX },
                None => CraftingItemDescriptor::Empty,
            },
            stack_size: i32::from(id.is_some()),
        };
        let production = NetworkItemInstanceDescriptor {
            id: i32::from(recipe.output.id),
            stack_size: recipe.output.count,
            aux_value: recipe.output.meta,
            block_runtime_id: recipe.output.block_runtime_id,
            user_data_buffer: vec![],
        };
        let uuid = Uuid::from_u128(u128::from(recipe.network_id));
        let unlocking = Some(RecipeUnlockingRequirement {
            context: UnlockingContext::AlwaysUnlocked,
            unlocking_ingredients: None,
        });

        match &recipe.shape {
            RecipeShape::Shaped { width, height, cells } => shaped_recipes.push(ShapedRecipe {
                recipe_unique_id: uuid.to_string(),
                width: *width as i32,
                height: *height as i32,
                ingredients: cells.iter().copied().map(ingredient).collect(),
                production_list: vec![production],
                recipe_id: uuid,
                recipe_tag: CRAFTING_TAG.to_string(),
                priority: 0,
                assume_symmetry: true,
                unlocking_requirement: unlocking,
                network_id: recipe.network_id,
            }),
            RecipeShape::Shapeless { ingredients } => shapeless_recipes.push(ShapelessRecipe {
                recipe_unique_id: uuid.to_string(),
                ingredient_list: ingredients.iter().copied().map(Some).map(ingredient).collect(),
                production_list: vec![production],
                recipe_id: uuid,
                recipe_tag: CRAFTING_TAG.to_string(),
                priority: 0,
                unlocking_requirement: unlocking,
                network_id: recipe.network_id,
            }),
        }
    }

    bedrock::protocol::v2168::packets::CraftingDataPacket {
        shaped_recipes,
        shapeless_recipes,
        multi_recipes: vec![],
        user_data_shapeless_recipes: vec![],
        shapeless_chemistry_recipes: vec![],
        shaped_chemistry_recipes: vec![],
        smithing_transform_recipes: vec![],
        smithing_trim_recipes: vec![],
        potion_mixes: vec![],
        container_mixes: vec![],
        material_reducers: vec![],
        clear_recipes: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: i16) -> ItemStack {
        ItemStack { id, count: 1, ..ItemStack::default() }
    }

    fn grid(cells: &[(usize, i16)]) -> Vec<ItemStack> {
        let mut grid = vec![ItemStack::air(); GRID_SIZE];
        for (slot, id) in cells {
            grid[*slot] = stack(*id);
        }
        grid
    }

    fn pickaxe() -> Recipe {
        Recipe {
            network_id: 1,
            shape: RecipeShape::Shaped {
                width: 3,
                height: 3,
                cells: vec![Some(1), Some(1), Some(1), None, Some(2), None, None, Some(2), None],
            },
            output: stack(9),
        }
    }

    fn stairs() -> Recipe {
        Recipe {
            network_id: 2,
            shape: RecipeShape::Shaped {
                width: 3,
                height: 3,
                cells: vec![Some(1), None, None, Some(1), Some(1), None, Some(1), Some(1), Some(1)],
            },
            output: stack(8),
        }
    }

    #[test]
    fn a_shaped_recipe_needs_its_exact_layout() {
        let full = grid(&[(0, 1), (1, 1), (2, 1), (4, 2), (7, 2)]);
        assert!(pickaxe().matches(&full));

        let wrong_item = grid(&[(0, 1), (1, 1), (2, 3), (4, 2), (7, 2)]);
        assert!(!pickaxe().matches(&wrong_item));

        let extra = grid(&[(0, 1), (1, 1), (2, 1), (4, 2), (7, 2), (8, 5)]);
        assert!(!pickaxe().matches(&extra));

        assert!(!pickaxe().matches(&grid(&[])));
    }

    #[test]
    fn a_shaped_recipe_may_be_shifted_and_mirrored() {
        let two_by_two = Recipe {
            network_id: 3,
            shape: RecipeShape::Shaped {
                width: 2,
                height: 2,
                cells: vec![Some(1), Some(1), Some(2), None],
            },
            output: stack(7),
        };

        assert!(two_by_two.matches(&grid(&[(0, 1), (1, 1), (3, 2)])));
        assert!(two_by_two.matches(&grid(&[(4, 1), (5, 1), (7, 2)])));
        assert!(two_by_two.matches(&grid(&[(0, 1), (1, 1), (4, 2)])));
        assert!(!two_by_two.matches(&grid(&[(0, 1), (2, 1), (3, 2)])));

        assert!(stairs().matches(&grid(&[(0, 1), (3, 1), (4, 1), (6, 1), (7, 1), (8, 1)])));
        assert!(stairs().matches(&grid(&[(2, 1), (4, 1), (5, 1), (6, 1), (7, 1), (8, 1)])));
    }

    #[test]
    fn a_shapeless_recipe_ignores_positions_but_not_counts() {
        let recipe = Recipe {
            network_id: 4,
            shape: RecipeShape::Shapeless { ingredients: vec![1, 1, 2] },
            output: stack(6),
        };

        assert!(recipe.matches(&grid(&[(0, 1), (5, 2), (8, 1)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2), (8, 2)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2), (8, 1), (1, 3)])));
    }

    #[test]
    fn client_slots_map_onto_the_shared_grid() {
        assert_eq!((28..32).map(|slot| grid_slot(slot, false)).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(3), Some(4)]);
        assert_eq!(grid_slot(32, false), None);
        assert_eq!(grid_slot(27, false), None);
        assert_eq!(grid_slot(32, true), Some(0));
        assert_eq!(grid_slot(40, true), Some(8));
        assert_eq!(grid_slot(41, true), None);
        assert_eq!(grid_slot(28, true), None);

        for slot in [0, 1, 3, 4] {
            assert_eq!(grid_slot(client_slot(slot, false), false), Some(slot));
        }
        for slot in 0..GRID_SIZE {
            assert_eq!(grid_slot(client_slot(slot, true), true), Some(slot));
        }
    }
}
