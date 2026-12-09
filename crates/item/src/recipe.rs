use crate::brewing::BrewingTable;
use crate::item_stack::ItemStack;
use bedrock::protocol::V2259 as BedrockProtocol;
use bedrock::protocol::v2168::types::{CraftingItemDescriptor, CraftingRecipeIngredient, NetworkItemInstanceDescriptor, RecipeUnlockingRequirement, ShapedRecipe, ShapelessRecipe, UnlockingContext};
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
#[serde(untagged)]
pub(crate) enum IngredientEntry {
    Item(String),
    Aux { item: String, aux: u32 },
    Tag { tag: String },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum RecipeEntry {
    Shaped {
        pattern: Vec<String>,
        key: HashMap<String, IngredientEntry>,
        #[serde(flatten)]
        result: ResultEntry,
    },
    Shapeless {
        ingredients: Vec<IngredientEntry>,
        #[serde(flatten)]
        result: ResultEntry,
    },
}

#[derive(Deserialize)]
pub(crate) struct ResultEntry {
    output: String,
    count: u16,
    #[serde(default)]
    aux: u32,
    #[serde(default)]
    priority: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ingredient {
    Item { id: i16, aux: Option<u32> },
    Tag { name: String, items: Box<[i16]> },
}

impl Ingredient {
    pub fn accepts(&self, stack: &ItemStack) -> bool {
        !stack.is_empty()
            && match self {
                Ingredient::Item { id, aux } => stack.id == *id && aux.is_none_or(|aux| stack.meta == aux),
                Ingredient::Tag { items, .. } => items.binary_search(&stack.id).is_ok(),
            }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecipeShape {
    Shaped { width: usize, height: usize, cells: Vec<Option<Ingredient>> },
    Shapeless { ingredients: Vec<Ingredient> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub network_id: u32,
    pub shape: RecipeShape,
    pub output: ItemStack,
    pub priority: i32,
}

impl Recipe {
    pub fn unique_id(&self) -> String {
        Uuid::from_u128(u128::from(self.network_id)).to_string()
    }

    /// Whether the grid holds exactly this recipe. The grid is `GRID_WIDTH` wide, a shaped recipe
    /// may sit anywhere in it and may be mirrored.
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

fn matches_shaped(grid: &[ItemStack], width: usize, height: usize, cells: &[Option<Ingredient>]) -> bool {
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

    let same = |mirrored: bool| {
        (0..height).all(|row| {
            (0..width).all(|col| {
                let stack = &grid[(min_row + row) * GRID_WIDTH + min_col + col];
                match &cells[row * width + if mirrored { width - 1 - col } else { col }] {
                    Some(ingredient) => ingredient.accepts(stack),
                    None => stack.is_empty(),
                }
            })
        })
    };

    same(false) || same(true)
}

fn matches_shapeless(grid: &[ItemStack], ingredients: &[Ingredient]) -> bool {
    let stacks: Vec<&ItemStack> = grid.iter().take(GRID_SIZE).filter(|stack| !stack.is_empty()).collect();
    if stacks.len() != ingredients.len() {
        return false;
    }
    let mut owner = vec![None; ingredients.len()];
    (0..stacks.len()).all(|stack| assign(stack, &stacks, ingredients, &mut owner, &mut vec![false; ingredients.len()]))
}

fn assign(stack: usize, stacks: &[&ItemStack], ingredients: &[Ingredient], owner: &mut [Option<usize>], visited: &mut [bool]) -> bool {
    for ingredient in 0..ingredients.len() {
        if visited[ingredient] || !ingredients[ingredient].accepts(stacks[stack]) {
            continue;
        }
        visited[ingredient] = true;
        if owner[ingredient].is_none_or(|other| assign(other, stacks, ingredients, owner, visited)) {
            owner[ingredient] = Some(stack);
            return true;
        }
    }
    false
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

pub fn in_grid(grid_slot: usize, workbench: bool) -> bool {
    workbench || (grid_slot % GRID_WIDTH < SMALL_GRID_WIDTH && grid_slot / GRID_WIDTH < SMALL_GRID_WIDTH)
}

pub fn client_slot(grid_slot: usize, workbench: bool) -> usize {
    if workbench {
        return 32 + grid_slot;
    }

    28 + grid_slot / GRID_WIDTH * SMALL_GRID_WIDTH + grid_slot % GRID_WIDTH
}

pub(crate) struct RecipeContext<'a> {
    pub item: &'a dyn Fn(&str) -> Option<i16>,
    pub tag: &'a dyn Fn(&str) -> Option<Box<[i16]>>,
    pub output: &'a dyn Fn(i16, u16, u32) -> ItemStack,
}

impl RecipeContext<'_> {
    fn ingredient(&self, entry: &IngredientEntry) -> Option<Ingredient> {
        match entry {
            IngredientEntry::Item(name) => Some(Ingredient::Item { id: (self.item)(name)?, aux: None }),
            IngredientEntry::Aux { item, aux } => Some(Ingredient::Item {
                id: (self.item)(item)?,
                aux: Some(*aux),
            }),
            IngredientEntry::Tag { tag } => Some(Ingredient::Tag {
                name: tag.clone(),
                items: (self.tag)(tag)?,
            }),
        }
    }

    fn result(&self, result: &ResultEntry) -> Option<ItemStack> {
        Some((self.output)((self.item)(&result.output)?, result.count, result.aux))
    }
}

pub(crate) fn parse_recipes(source: &str, context: &RecipeContext) -> Result<(Vec<Recipe>, usize), serde_json::Error> {
    let file: RecipeFile = serde_json::from_str(source)?;
    let mut recipes = Vec::with_capacity(file.recipes.len());
    let mut skipped = 0;

    for entry in file.recipes {
        let (shape, result) = match &entry {
            RecipeEntry::Shaped { pattern, key, result } => (shaped(pattern, key, context), result),
            RecipeEntry::Shapeless { ingredients, result } => (shapeless(ingredients, context), result),
        };

        match shape.zip(context.result(result)) {
            Some((shape, output)) => recipes.push(Recipe {
                network_id: recipes.len() as u32 + 1,
                shape,
                output,
                priority: result.priority,
            }),
            None => skipped += 1,
        }
    }

    Ok((recipes, skipped))
}

fn shaped(pattern: &[String], key: &HashMap<String, IngredientEntry>, context: &RecipeContext) -> Option<RecipeShape> {
    let height = pattern.len();
    let width = pattern.first()?.chars().count();
    if height == 0 || width == 0 || height > GRID_WIDTH || width > GRID_WIDTH || pattern.iter().any(|row| row.chars().count() != width) {
        return None;
    }

    let mut cells = Vec::with_capacity(width * height);
    for symbol in pattern.iter().flat_map(|row| row.chars()) {
        cells.push(match symbol {
            ' ' => None,
            symbol => Some(context.ingredient(key.get(&symbol.to_string())?)?),
        });
    }

    Some(RecipeShape::Shaped { width, height, cells })
}

fn shapeless(ingredients: &[IngredientEntry], context: &RecipeContext) -> Option<RecipeShape> {
    if ingredients.is_empty() || ingredients.len() > GRID_SIZE {
        return None;
    }

    let ingredients = ingredients.iter().map(|entry| context.ingredient(entry)).collect::<Option<Vec<_>>>()?;
    Some(RecipeShape::Shapeless { ingredients })
}

pub(crate) fn crafting_packet(recipes: &[Recipe], name_of: &dyn Fn(i16) -> Option<String>, brewing: &BrewingTable) -> bedrock::protocol::v2168::packets::CraftingDataPacket<BedrockProtocol> {
    let mut shaped_recipes = Vec::new();
    let mut shapeless_recipes = Vec::new();

    for recipe in recipes {
        let ingredient = |ingredient: Option<&Ingredient>| {
            let descriptor = match ingredient {
                Some(Ingredient::Item { id, aux }) => name_of(*id).map(|item_id| CraftingItemDescriptor::Name {
                    item_id,
                    aux_value: aux.map_or(ANY_AUX, |aux| aux as i32),
                }),
                Some(Ingredient::Tag { name, .. }) => Some(CraftingItemDescriptor::ItemTag { item_tag: name.clone() }),
                None => None,
            };
            CraftingRecipeIngredient {
                stack_size: i32::from(descriptor.is_some()),
                descriptor: descriptor.unwrap_or(CraftingItemDescriptor::Empty),
            }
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
            context: UnlockingContext::None,
            unlocking_ingredients: None,
        });

        match &recipe.shape {
            RecipeShape::Shaped { width, height, cells } => shaped_recipes.push(ShapedRecipe {
                recipe_unique_id: uuid.to_string(),
                width: *width as i32,
                height: *height as i32,
                ingredients: cells.iter().map(Option::as_ref).map(ingredient).collect(),
                production_list: vec![production],
                recipe_id: uuid,
                recipe_tag: CRAFTING_TAG.to_string(),
                priority: recipe.priority,
                assume_symmetry: true,
                unlocking_requirement: unlocking,
                network_id: recipe.network_id,
            }),
            RecipeShape::Shapeless { ingredients } => shapeless_recipes.push(ShapelessRecipe {
                recipe_unique_id: uuid.to_string(),
                ingredient_list: ingredients.iter().map(Some).map(ingredient).collect(),
                production_list: vec![production],
                recipe_id: uuid,
                recipe_tag: CRAFTING_TAG.to_string(),
                priority: recipe.priority,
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
        potion_mixes: brewing.packet_potion_mixes(),
        container_mixes: brewing.packet_container_mixes(),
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

    fn item(id: i16) -> Ingredient {
        Ingredient::Item { id, aux: None }
    }

    fn tag(items: &[i16]) -> Ingredient {
        Ingredient::Tag {
            name: "test:tag".into(),
            items: items.into(),
        }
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
                cells: vec![Some(item(1)), Some(item(1)), Some(item(1)), None, Some(item(2)), None, None, Some(item(2)), None],
            },
            output: stack(9),
            priority: 0,
        }
    }

    fn stairs() -> Recipe {
        Recipe {
            network_id: 2,
            shape: RecipeShape::Shaped {
                width: 3,
                height: 3,
                cells: vec![Some(item(1)), None, None, Some(item(1)), Some(item(1)), None, Some(item(1)), Some(item(1)), Some(item(1))],
            },
            output: stack(8),
            priority: 0,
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
                cells: vec![Some(item(1)), Some(item(1)), Some(item(2)), None],
            },
            output: stack(7),
            priority: 0,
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
            shape: RecipeShape::Shapeless {
                ingredients: vec![item(1), item(1), item(2)],
            },
            output: stack(6),
            priority: 0,
        };

        assert!(recipe.matches(&grid(&[(0, 1), (5, 2), (8, 1)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2), (8, 2)])));
        assert!(!recipe.matches(&grid(&[(0, 1), (5, 2), (8, 1), (1, 3)])));
    }

    #[test]
    fn a_tag_accepts_any_of_its_items_and_mixes_with_exact_items() {
        let recipe = Recipe {
            network_id: 5,
            shape: RecipeShape::Shapeless {
                ingredients: vec![tag(&[1, 2, 3]), item(1)],
            },
            output: stack(6),
            priority: 0,
        };

        assert!(recipe.matches(&grid(&[(0, 1), (1, 2)])));
        assert!(recipe.matches(&grid(&[(0, 2), (1, 1)])));
        assert!(!recipe.matches(&grid(&[(0, 2), (1, 3)])));

        let sticks = Recipe {
            network_id: 6,
            shape: RecipeShape::Shaped {
                width: 1,
                height: 2,
                cells: vec![Some(tag(&[1, 2])), Some(tag(&[1, 2]))],
            },
            output: stack(7),
            priority: 0,
        };
        assert!(sticks.matches(&grid(&[(0, 1), (3, 2)])));
        assert!(!sticks.matches(&grid(&[(0, 1), (3, 3)])));
    }

    #[test]
    fn an_ingredient_with_an_aux_value_needs_that_meta() {
        let white = Ingredient::Item { id: 4, aux: Some(0) };
        let mut stack = stack(4);
        assert!(white.accepts(&stack));
        stack.meta = 3;
        assert!(!white.accepts(&stack));
        assert!(item(4).accepts(&stack));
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
