use crate::block::BlockId;
use crate::block::component::brewing_stand_component::BrewingStandComponent;
use crate::block::state::block_state::BlockState;
use crate::inventory::Inventory;
use crate::inventory::container::Container;
use crate::item::brewing::BrewingTable;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::Stored;
use crate::level::block_tick::TickCtx;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bevy_ecs::prelude::{Component, Entity, Res};
use chorus_vanilla_data::block_id;
use glam::Vec3;

pub const BREWING_SLOTS: usize = 5;
pub const INGREDIENT_SLOT: usize = 0;
pub const FIRST_BOTTLE_SLOT: usize = 1;
pub const BOTTLE_SLOTS: usize = 3;
pub const FUEL_SLOT: usize = 4;
pub const BREW_TICKS: i16 = 400;

const BREWED_SOUND: &str = "potion.brewed";
const NO_SOUND_DATA: i32 = -1;
const COOK_TIME: &str = "CookTime";
const FUEL_AMOUNT: &str = "FuelAmount";
const FUEL_TOTAL: &str = "FuelTotal";

const BOTTLE_BITS: [&str; BOTTLE_SLOTS] = ["brewing_stand_slot_a_bit", "brewing_stand_slot_b_bit", "brewing_stand_slot_c_bit"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrewingStep {
    pub items: bool,
    pub brewed: bool,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brewing {
    pub brew_time: i16,
    pub fuel_amount: i16,
    pub fuel_total: i16,
    ingredient: i16,
}

fn stack(slots: &Inventory, slot: usize) -> ItemStack {
    slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
}

fn take_one(slots: &mut Inventory, slot: usize) {
    let held = stack(slots, slot);
    let left = if held.count > 1 { ItemStack { count: held.count - 1, ..held } } else { ItemStack::air() };
    slots.set(slot, left);
}

pub fn bottles_present(slots: &Inventory) -> [bool; BOTTLE_SLOTS] {
    std::array::from_fn(|index| !stack(slots, FIRST_BOTTLE_SLOT + index).is_empty())
}

fn has_mix(slots: &Inventory, table: &BrewingTable) -> bool {
    let ingredient = stack(slots, INGREDIENT_SLOT);
    (FIRST_BOTTLE_SLOT..FIRST_BOTTLE_SLOT + BOTTLE_SLOTS).any(|slot| table.mix(&ingredient, &stack(slots, slot)).is_some())
}

fn short_of(stored: &Stored, key: &str) -> i16 {
    match stored.get(key) {
        Some(nbtx::Value::Short(value)) => (*value).max(0),
        _ => 0,
    }
}

pub fn load_stand_slots(_: &BrewingStandComponent, stored: &Stored, items: Res<ItemRegistry>) -> Option<Container> {
    Some(Container::restored(BREWING_SLOTS, stored, &items))
}

impl Brewing {
    pub fn load(_: &BrewingStandComponent, stored: &Stored) -> Option<Self> {
        let fuel_amount = short_of(stored, FUEL_AMOUNT);
        Some(Self {
            brew_time: short_of(stored, COOK_TIME),
            fuel_amount,
            fuel_total: short_of(stored, FUEL_TOTAL).max(fuel_amount),
            ingredient: 0,
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(FUEL_TOTAL.into(), nbtx::Value::Short(self.fuel_total));
        tag.insert(FUEL_AMOUNT.into(), nbtx::Value::Short(self.fuel_amount));
        tag.insert(COOK_TIME.into(), nbtx::Value::Short(self.brew_time));
    }

    fn has_fuel(&self, slots: &Inventory, table: &BrewingTable) -> bool {
        self.fuel_amount > 0 || table.fuel_uses(&stack(slots, FUEL_SLOT)).is_some()
    }

    pub fn can_brew(&self, slots: &Inventory, table: &BrewingTable) -> bool {
        self.fuel_amount > 0 && has_mix(slots, table)
    }

    pub fn wants_tick(&self, slots: &Inventory, table: &BrewingTable) -> bool {
        self.brew_time > 0 || (has_mix(slots, table) && self.has_fuel(slots, table))
    }

    fn load_fuel(&mut self, slots: &mut Inventory, table: &BrewingTable) -> bool {
        if self.fuel_amount != 0 {
            return false;
        }
        let Some(uses) = table.fuel_uses(&stack(slots, FUEL_SLOT)) else {
            return false;
        };
        self.fuel_amount = i16::from(uses);
        self.fuel_total = i16::from(uses);
        take_one(slots, FUEL_SLOT);
        true
    }

    fn brew(slots: &mut Inventory, table: &BrewingTable) {
        let ingredient = stack(slots, INGREDIENT_SLOT);
        for slot in FIRST_BOTTLE_SLOT..FIRST_BOTTLE_SLOT + BOTTLE_SLOTS {
            if let Some(result) = table.mix(&ingredient, &stack(slots, slot)) {
                slots.set(slot, result);
            }
        }
        take_one(slots, INGREDIENT_SLOT);
    }

    pub fn advance(&mut self, slots: &mut Inventory, table: &BrewingTable) -> BrewingStep {
        let mut items = self.load_fuel(slots, table);
        let can_brew = self.can_brew(slots, table);
        let current = stack(slots, INGREDIENT_SLOT).id;
        let mut brewed = false;
        if self.brew_time > 0 && self.ingredient == 0 {
            self.ingredient = current;
        }

        if self.brew_time < 1 {
            if can_brew {
                self.brew_time = BREW_TICKS;
                self.ingredient = current;
            }
        } else {
            self.brew_time -= 1;
            if self.brew_time == 0 && can_brew {
                Self::brew(slots, table);
                self.fuel_amount -= 1;
                brewed = true;
                items = true;
            } else if !(can_brew && self.ingredient == current) {
                self.brew_time = 0;
            }
        }
        BrewingStep { items, brewed }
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

pub fn brew(tick: &mut TickCtx, stand: Entity, brewing: &Brewing, recipes: Res<RecipeRegistry>) {
    let Some(container) = tick.get::<Container>(stand) else { return };
    let mut slots = container.slots.clone();
    let mut next = *brewing;
    let step = next.advance(&mut slots, recipes.brewing());
    if step.items
        && let Some(container) = tick.get_mut::<Container>(stand)
    {
        container.slots = slots.clone();
    }
    if next != *brewing
        && let Some(brewing) = tick.get_mut::<Brewing>(stand)
    {
        *brewing = next;
    }
    let pos = tick.pos();
    if let Some(variant) = block_variant(tick.registry(), tick.id(), bottles_present(&slots)).filter(|&variant| variant != tick.id()) {
        tick.set(pos, 0, variant);
    }
    if step.brewed {
        let dimension = DimensionId(tick.dimension().id);
        tick.write(LevelSoundRequest {
            dimension,
            name: BREWED_SOUND.into(),
            position: pos.as_vec3() + Vec3::splat(0.5),
            data: NO_SOUND_DATA,
            source: None,
        });
    }
    if !next.wants_tick(&slots, recipes.brewing()) {
        tick.idle(stand);
    }
}
