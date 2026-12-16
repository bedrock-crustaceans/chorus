use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::state::block_state::BlockState;
use crate::inventory::Inventory;
use crate::item::brewing::BrewingTable;
use crate::item::item_stack::ItemStack;
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::player::persistence::{restore_slots, stored_slots};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::world::block_entity::{Activation, BlockEntityBehavior, BlockEntityChanges, BlockEntityContext, BlockEntityOutcome, BlockEntitySound, BlockEntityState};
use chorus_vanilla_data::block_id;
use std::any::Any;

pub const BREWING_SLOTS: usize = 5;
pub const INGREDIENT_SLOT: usize = 0;
pub const FIRST_BOTTLE_SLOT: usize = 1;
pub const BOTTLE_SLOTS: usize = 3;
pub const FUEL_SLOT: usize = 4;
pub const BREW_TICKS: i16 = 400;

pub const BREWING_STAND_ID: &str = "BrewingStand";

const BREWED_SOUND: &str = "potion.brewed";
const NO_SOUND_DATA: i32 = -1;

const BOTTLE_BITS: [&str; BOTTLE_SLOTS] = ["brewing_stand_slot_a_bit", "brewing_stand_slot_b_bit", "brewing_stand_slot_c_bit"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrewingStep {
    pub changes: BlockEntityChanges,
    pub brewed: bool,
}

#[derive(Clone)]
pub struct BrewingStandState {
    pub slots: Inventory,
    pub brew_time: i16,
    pub fuel_amount: i16,
    pub fuel_total: i16,
    ingredient: i16,
    active: bool,
}

impl Default for BrewingStandState {
    fn default() -> Self {
        Self::new()
    }
}

impl BrewingStandState {
    pub fn new() -> Self {
        Self {
            slots: Inventory::new(BREWING_SLOTS),
            brew_time: 0,
            fuel_amount: 0,
            fuel_total: 0,
            ingredient: 0,
            active: false,
        }
    }

    fn stack(&self, slot: usize) -> ItemStack {
        self.slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
    }

    fn take_one(&mut self, slot: usize) {
        let held = self.stack(slot);
        let left = if held.count > 1 { ItemStack { count: held.count - 1, ..held } } else { ItemStack::air() };
        self.slots.set(slot, left);
    }

    pub fn bottles_present(&self) -> [bool; BOTTLE_SLOTS] {
        std::array::from_fn(|index| !self.stack(FIRST_BOTTLE_SLOT + index).is_empty())
    }

    fn has_mix(&self, table: &BrewingTable) -> bool {
        let ingredient = self.stack(INGREDIENT_SLOT);
        (FIRST_BOTTLE_SLOT..FIRST_BOTTLE_SLOT + BOTTLE_SLOTS).any(|slot| table.mix(&ingredient, &self.stack(slot)).is_some())
    }

    fn has_fuel(&self, table: &BrewingTable) -> bool {
        self.fuel_amount > 0 || table.fuel_uses(&self.stack(FUEL_SLOT)).is_some()
    }

    pub fn can_brew(&self, table: &BrewingTable) -> bool {
        self.fuel_amount > 0 && self.has_mix(table)
    }

    pub fn wants_tick(&self, table: &BrewingTable) -> bool {
        self.brew_time > 0 || (self.has_mix(table) && self.has_fuel(table))
    }

    fn load_fuel(&mut self, table: &BrewingTable) -> bool {
        if self.fuel_amount != 0 {
            return false;
        }
        let Some(uses) = table.fuel_uses(&self.stack(FUEL_SLOT)) else {
            return false;
        };
        self.fuel_amount = i16::from(uses);
        self.fuel_total = i16::from(uses);
        self.take_one(FUEL_SLOT);
        true
    }

    fn brew(&mut self, table: &BrewingTable) {
        let ingredient = self.stack(INGREDIENT_SLOT);
        for slot in FIRST_BOTTLE_SLOT..FIRST_BOTTLE_SLOT + BOTTLE_SLOTS {
            if let Some(result) = table.mix(&ingredient, &self.stack(slot)) {
                self.slots.set(slot, result);
            }
        }
        self.take_one(INGREDIENT_SLOT);
    }

    pub fn advance(&mut self, table: &BrewingTable) -> BrewingStep {
        let before = (self.brew_time, self.fuel_amount, self.fuel_total);
        let mut stored = self.load_fuel(table);
        let can_brew = self.can_brew(table);
        let mut brewed = false;

        if self.brew_time < 1 {
            if can_brew {
                self.brew_time = BREW_TICKS;
                self.ingredient = self.stack(INGREDIENT_SLOT).id;
            }
        } else {
            self.brew_time -= 1;
            if self.brew_time == 0 && can_brew {
                self.brew(table);
                self.fuel_amount -= 1;
                brewed = true;
                stored = true;
            } else if !(can_brew && self.ingredient == self.stack(INGREDIENT_SLOT).id) {
                self.brew_time = 0;
            }
        }
        self.active = self.wants_tick(table);

        BrewingStep {
            changes: BlockEntityChanges {
                items: stored,
                progress: before != (self.brew_time, self.fuel_amount, self.fuel_total),
            },
            brewed,
        }
    }
}

fn bottle_bits(blocks: &BlockRegistry, block_id: BlockId) -> Option<[bool; BOTTLE_SLOTS]> {
    let permutation = blocks.get_permutation(block_id)?;
    let bit = |name: &str| matches!(permutation.get_states().get(name), Some(BlockState::Bool(true)));
    Some(BOTTLE_BITS.map(bit))
}

pub fn block_variant(blocks: &BlockRegistry, block_id: BlockId, bottles: [bool; BOTTLE_SLOTS]) -> Option<BlockId> {
    if bottle_bits(blocks, block_id)? == bottles {
        return Some(block_id);
    }
    let states: Vec<(&str, BlockState)> = BOTTLE_BITS.iter().zip(bottles).map(|(name, present)| (*name, BlockState::Bool(present))).collect();
    blocks.get_block_id_with_states(block_id::BREWING_STAND, &states)
}

pub fn brewing_to_nbt(mut tag: nbtx::Compound, state: &BrewingStandState, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    tag.insert("FuelTotal".into(), nbtx::Value::Short(state.fuel_total));
    tag.insert("FuelAmount".into(), nbtx::Value::Short(state.fuel_amount));
    tag.insert("CookTime".into(), nbtx::Value::Short(state.brew_time));
    tag.insert("Items".into(), slots_to_nbt(&stored_slots(&state.slots, items, blocks)));
    nbtx::Value::Compound(tag)
}

fn short_of(tag: &nbtx::Compound, key: &str) -> i16 {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Short(value)) => (*value).max(0),
        _ => 0,
    }
}

pub fn brewing_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry, resolve: &dyn Fn(&nbtx::Compound) -> Option<i32>) -> BrewingStandState {
    let mut state = BrewingStandState::new();
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut state.slots, items, resolve);
        state.brew_time = short_of(tag, "CookTime");
        state.fuel_amount = short_of(tag, "FuelAmount");
        state.fuel_total = short_of(tag, "FuelTotal").max(state.fuel_amount);
        state.ingredient = state.stack(INGREDIENT_SLOT).id;
    }
    state
}

impl BlockEntityState for BrewingStandState {
    fn tick(&mut self, ctx: &BlockEntityContext) -> BlockEntityOutcome {
        let step = self.advance(ctx.recipes.brewing());
        BlockEntityOutcome {
            dirty: step.changes.items,
            replace_block: block_variant(ctx.blocks, ctx.block_id, self.bottles_present()),
            changed: step.changes,
            sounds: if step.brewed {
                vec![BlockEntitySound {
                    name: BREWED_SOUND,
                    data: NO_SOUND_DATA,
                }]
            } else {
                Vec::new()
            },
        }
    }

    fn is_active(&self) -> bool {
        self.active
    }

    fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value {
        let base = ctx
            .blocks
            .component::<BlockEntityComponent>(ctx.block_id)
            .map_or_else(nbtx::Compound::new, |component| component.base_tag(ctx.position.x, ctx.position.y, ctx.position.z));
        brewing_to_nbt(base, self, ctx.items, ctx.blocks)
    }

    fn drops(&self) -> Vec<ItemStack> {
        self.slots.slots().iter().filter(|stack| !stack.is_empty()).cloned().collect()
    }

    fn inventory(&self) -> Option<&Inventory> {
        Some(&self.slots)
    }

    fn inventory_mut(&mut self) -> Option<&mut Inventory> {
        Some(&mut self.slots)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub struct BrewingBehavior;

impl BlockEntityBehavior for BrewingBehavior {
    fn activation(&self) -> Activation {
        Activation::WhileActive
    }

    fn create(&self, nbt: Option<&nbtx::Value>, ctx: &BlockEntityContext) -> Box<dyn BlockEntityState> {
        Box::new(nbt.map_or_else(BrewingStandState::new, |nbt| brewing_from_nbt(nbt, ctx.items, &|tag| ctx.level.resolve_block_tag(ctx.dimension, tag))))
    }

    fn nbt_is_active(&self, nbt: &nbtx::Value, ctx: &BlockEntityContext) -> bool {
        brewing_from_nbt(nbt, ctx.items, &|tag| ctx.level.resolve_block_tag(ctx.dimension, tag)).wants_tick(ctx.recipes.brewing())
    }
}
