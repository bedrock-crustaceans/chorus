use super::offers::{CraftOffer, OfferCost};
use super::slots::{Inventory, PlayerInventory};
use crate::item::item_data::ItemLock;
use crate::item::item_stack::ItemStack;
use crate::item::recipe::{self, MAX_CRAFTS, Recipe};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Container {
    Main,
    Armor,
    Offhand,
    Ui,
    Open,
    CreatedOutput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotAddress {
    pub container: Container,
    pub slot: usize,
}

impl SlotAddress {
    pub const fn new(container: Container, slot: usize) -> Self {
        Self { container, slot }
    }
}

/// A slot together with the stack id the client believes it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotRef {
    pub address: SlotAddress,
    pub stack_id: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StackAction {
    Take { amount: u16, source: SlotRef, destination: SlotRef },
    Place { amount: u16, source: SlotRef, destination: SlotRef },
    Swap { source: SlotRef, destination: SlotRef },
    Drop { amount: u16, source: SlotRef, randomly: bool },
    Destroy { amount: u16, source: SlotRef },
    CraftCreative { item: ItemStack },
    CraftRecipe { recipe: Recipe, times: u16 },
    CraftOffer { offer: CraftOffer },
    CraftAnvil { rename: Option<String> },
    Consume { amount: u16, source: SlotRef },
}

impl StackAction {
    pub fn slots(&self) -> Vec<SlotAddress> {
        match self {
            Self::Take { source, destination, .. } | Self::Place { source, destination, .. } | Self::Swap { source, destination } => vec![source.address, destination.address],
            Self::Drop { source, .. } | Self::Destroy { source, .. } | Self::Consume { source, .. } => vec![source.address],
            Self::CraftCreative { .. } | Self::CraftRecipe { .. } | Self::CraftOffer { .. } | Self::CraftAnvil { .. } => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackError {
    InvalidSlot,
    StackIdMismatch,
    EmptySource,
    InvalidAmount,
    DifferentItem,
    StackFull,
    NotAllowed,
    RecipeMismatch,
    MissingMaterials,
    InsufficientLevels,
}

pub type OpenAccepts<'a> = &'a dyn Fn(usize, &ItemStack) -> bool;
pub type ArmorAccepts<'a> = &'a dyn Fn(usize, &ItemStack) -> bool;
pub type UiAccepts<'a> = &'a dyn Fn(usize, &ItemStack) -> bool;
pub type OfferEvaluator<'a> = &'a dyn Fn(&Inventory, Option<&str>, bool, i32) -> Option<CraftOffer>;

pub struct RequestRules<'a> {
    pub creative: bool,
    pub can_drop: bool,
    pub levels: i32,
    pub large_grid: bool,
    pub max_stack: &'a dyn Fn(&ItemStack) -> u16,
    pub open_accepts: Option<OpenAccepts<'a>>,
    pub armor_accepts: Option<ArmorAccepts<'a>>,
    pub ui_accepts: Option<UiAccepts<'a>>,
    pub craft_offer: Option<OfferEvaluator<'a>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub touched: Vec<SlotAddress>,
    pub drops: Vec<(ItemStack, bool)>,
    pub levels_spent: i32,
    pub offers_crafted: u32,
}

/// Runs every action against a scratch copy of the inventory and only commits it when all of them
/// pass, so a failing request leaves the inventory untouched.
pub fn apply(inventory: &mut PlayerInventory, actions: &[StackAction], rules: &RequestRules) -> Result<Applied, StackError> {
    apply_with_open(inventory, None, actions, rules)
}

/// Like `apply`, with an external container such as a chest addressable as `Container::Open`.
pub fn apply_with_open(inventory: &mut PlayerInventory, open: Option<&mut Inventory>, actions: &[StackAction], rules: &RequestRules) -> Result<Applied, StackError> {
    let mut context = RequestContext {
        scratch: inventory.clone(),
        open: open.as_deref().cloned(),
        created: ItemStack::air(),
        crafting: None,
        applied: Applied::default(),
        rules,
    };

    for action in actions {
        context.process(action)?;
    }
    context.finish_crafting()?;

    *inventory = context.scratch;
    if let (Some(open), Some(scratch)) = (open, context.open) {
        *open = scratch;
    }
    Ok(context.applied)
}

struct RequestContext<'a> {
    scratch: PlayerInventory,
    open: Option<Inventory>,
    created: ItemStack,
    crafting: Option<PendingCraft>,
    applied: Applied,
    rules: &'a RequestRules<'a>,
}

/// What a crafting request still has to take out of its slots.
struct PendingCraft {
    owed: Vec<(SlotAddress, u16)>,
}

impl RequestContext<'_> {
    fn process(&mut self, action: &StackAction) -> Result<(), StackError> {
        match action {
            StackAction::Take { amount, source, destination } | StackAction::Place { amount, source, destination } => self.transfer(*amount, source, destination),
            StackAction::Swap { source, destination } => self.swap(source, destination),
            StackAction::Drop { amount, source, randomly } => self.drop(*amount, source, *randomly),
            StackAction::Destroy { amount, source } => self.destroy(*amount, source),
            StackAction::CraftCreative { item } => self.craft_creative(item),
            StackAction::CraftRecipe { recipe, times } => self.craft_recipe(recipe, *times),
            StackAction::CraftOffer { offer } => self.craft_offer(offer),
            StackAction::CraftAnvil { rename } => self.craft_anvil(rename.as_deref()),
            StackAction::Consume { amount, source } => self.consume(*amount, source),
        }
    }

    fn craft_recipe(&mut self, recipe: &Recipe, times: u16) -> Result<(), StackError> {
        if self.crafting.is_some() || times == 0 || times > MAX_CRAFTS {
            return Err(StackError::InvalidAmount);
        }

        let large = self.rules.large_grid;
        let grid = self.scratch.crafting_grid(large);
        if !recipe.matches(&grid) {
            return Err(StackError::RecipeMismatch);
        }

        let mut owed = Vec::new();
        for (cell, stack) in grid.iter().enumerate() {
            if stack.is_empty() {
                continue;
            }
            if stack.count < times {
                return Err(StackError::RecipeMismatch);
            }
            owed.push((SlotAddress::new(Container::Ui, recipe::client_slot(cell, large)), times));
        }

        self.created = recipe.output_times(times);
        self.crafting = Some(PendingCraft { owed });
        Ok(())
    }

    fn craft_anvil(&mut self, rename: Option<&str>) -> Result<(), StackError> {
        let evaluate = self.rules.craft_offer.ok_or(StackError::NotAllowed)?;
        let offer = evaluate(self.scratch.ui(), rename, self.rules.creative, self.rules.levels).ok_or(StackError::RecipeMismatch)?;
        self.craft_offer(&offer)
    }

    fn craft_offer(&mut self, offer: &CraftOffer) -> Result<(), StackError> {
        if self.crafting.is_some() {
            return Err(StackError::InvalidAmount);
        }

        let creative = self.rules.creative;
        let charged: &[OfferCost] = if creative { &[] } else { &offer.charged };
        let mut owed = Vec::new();
        for cost in offer.consumed.iter().chain(charged) {
            let held = self
                .inventory(cost.address.container)
                .and_then(|inventory| inventory.get(cost.address.slot))
                .ok_or(StackError::InvalidSlot)?;
            if !held.is_same(&cost.stack) || held.count < cost.stack.count {
                return Err(StackError::MissingMaterials);
            }
            owed.push((cost.address, cost.stack.count));
        }
        if !creative && self.rules.levels < offer.levels_required {
            return Err(StackError::InsufficientLevels);
        }

        self.created = offer.output.clone();
        self.crafting = Some(PendingCraft { owed });
        self.applied.offers_crafted += 1;
        if !creative {
            self.applied.levels_spent += offer.levels_spent;
        }
        Ok(())
    }

    fn consume(&mut self, amount: u16, source: &SlotRef) -> Result<(), StackError> {
        let Some(pending) = self.crafting.as_ref() else {
            return Err(StackError::RecipeMismatch);
        };
        let Some(position) = pending.owed.iter().position(|(address, owed)| *address == source.address && *owed >= amount) else {
            return Err(StackError::RecipeMismatch);
        };

        let stack = self.checked_source(source, amount)?;
        self.store(source.address, remaining(stack, amount));
        if let Some(pending) = self.crafting.as_mut() {
            pending.owed[position].1 -= amount;
        }
        Ok(())
    }

    fn finish_crafting(&self) -> Result<(), StackError> {
        match &self.crafting {
            Some(pending) if pending.owed.iter().any(|(_, owed)| *owed != 0) || !self.created.is_empty() => Err(StackError::RecipeMismatch),
            _ => Ok(()),
        }
    }

    fn transfer(&mut self, amount: u16, source: &SlotRef, destination: &SlotRef) -> Result<(), StackError> {
        if source.address == destination.address || destination.address.container == Container::CreatedOutput {
            return Err(StackError::InvalidSlot);
        }

        let moved = self.checked_source(source, amount)?;
        check_lock(&moved, destination.address)?;
        let mut held = self.stack(destination)?;
        self.check_id(destination)?;
        let max = (self.rules.max_stack)(&moved);
        if !held.is_empty() && !held.is_same(&moved) {
            if !self.replaces_in_creative(source, &held, &moved) {
                return Err(StackError::DifferentItem);
            }
            held = ItemStack::air();
        }
        if held.count.checked_add(amount).is_none_or(|total| total > max) {
            return Err(StackError::StackFull);
        }
        let placed = ItemStack { count: held.count + amount, ..moved };
        self.check_accepts(destination.address, &placed)?;

        let source_stack = self.stack(source)?;
        self.store(source.address, remaining(source_stack, amount));
        self.store(destination.address, placed);
        Ok(())
    }

    fn replaces_in_creative(&self, source: &SlotRef, held: &ItemStack, moved: &ItemStack) -> bool {
        self.rules.creative && source.address.container == Container::CreatedOutput && !held.is_empty() && !held.is_same(moved)
    }

    fn swap(&mut self, source: &SlotRef, destination: &SlotRef) -> Result<(), StackError> {
        if source.address == destination.address || source.address.container == Container::CreatedOutput || destination.address.container == Container::CreatedOutput {
            return Err(StackError::InvalidSlot);
        }

        let first = self.stack(source)?;
        let second = self.stack(destination)?;
        check_lock(&first, destination.address)?;
        check_lock(&second, source.address)?;
        self.check_id(source)?;
        self.check_id(destination)?;
        self.check_accepts(source.address, &second)?;
        self.check_accepts(destination.address, &first)?;

        self.store(source.address, second);
        self.store(destination.address, first);
        Ok(())
    }

    fn drop(&mut self, amount: u16, source: &SlotRef, randomly: bool) -> Result<(), StackError> {
        if !self.rules.can_drop {
            return Err(StackError::NotAllowed);
        }

        let dropped = self.checked_source(source, amount)?;
        if !lock_of(&dropped).allows_drop() {
            return Err(StackError::NotAllowed);
        }
        let stack = self.stack(source)?;
        self.store(source.address, remaining(stack, amount));
        self.applied.drops.push((ItemStack { count: amount, ..dropped }, randomly));
        Ok(())
    }

    fn destroy(&mut self, amount: u16, source: &SlotRef) -> Result<(), StackError> {
        if !self.rules.creative {
            return Err(StackError::NotAllowed);
        }

        self.checked_source(source, amount)?;
        let stack = self.stack(source)?;
        self.store(source.address, remaining(stack, amount));
        Ok(())
    }

    fn craft_creative(&mut self, item: &ItemStack) -> Result<(), StackError> {
        if !self.rules.creative {
            return Err(StackError::NotAllowed);
        }
        if item.id == 0 {
            return Err(StackError::EmptySource);
        }

        self.created = ItemStack {
            count: (self.rules.max_stack)(item).max(1),
            ..item.clone()
        };
        Ok(())
    }

    fn checked_source(&mut self, source: &SlotRef, amount: u16) -> Result<ItemStack, StackError> {
        let stack = self.stack(source)?;
        self.check_id(source)?;
        if stack.is_empty() {
            return Err(StackError::EmptySource);
        }
        if amount == 0 || amount > stack.count {
            return Err(StackError::InvalidAmount);
        }

        Ok(stack)
    }

    fn check_accepts(&self, address: SlotAddress, stack: &ItemStack) -> Result<(), StackError> {
        let accepts = match address.container {
            Container::Open => self.rules.open_accepts,
            Container::Armor => self.rules.armor_accepts,
            Container::Ui => self.rules.ui_accepts,
            _ => None,
        };
        let accepted = stack.is_empty() || accepts.is_none_or(|accepts| accepts(address.slot, stack));

        if accepted { Ok(()) } else { Err(StackError::NotAllowed) }
    }

    fn check_id(&mut self, slot: &SlotRef) -> Result<(), StackError> {
        let address = slot.address;
        if address.container == Container::CreatedOutput || self.applied.touched.contains(&address) {
            return Ok(());
        }

        let current = self.inventory(address.container).map_or(0, |inventory| inventory.stack_id(address.slot));
        let expected = if slot.stack_id < 0 {
            self.scratch.requested_stack_id(slot.stack_id, address)
        } else {
            Some(slot.stack_id)
        };

        if expected == Some(current) { Ok(()) } else { Err(StackError::StackIdMismatch) }
    }

    fn inventory(&self, container: Container) -> Option<&Inventory> {
        match container {
            Container::Main => Some(self.scratch.main()),
            Container::Armor => Some(self.scratch.armor()),
            Container::Offhand => Some(self.scratch.offhand()),
            Container::Ui => Some(self.scratch.ui()),
            Container::Open => self.open.as_ref(),
            Container::CreatedOutput => None,
        }
    }

    fn inventory_mut(&mut self, container: Container) -> Option<&mut Inventory> {
        match container {
            Container::Main => Some(self.scratch.main_mut()),
            Container::Armor => Some(self.scratch.armor_mut()),
            Container::Offhand => Some(self.scratch.offhand_mut()),
            Container::Ui => Some(self.scratch.ui_mut()),
            Container::Open => self.open.as_mut(),
            Container::CreatedOutput => None,
        }
    }

    fn stack(&self, slot: &SlotRef) -> Result<ItemStack, StackError> {
        let address = slot.address;
        let stack = match address.container {
            Container::CreatedOutput => Some(&self.created),
            container => self.inventory(container).and_then(|inventory| inventory.get(address.slot)),
        };

        stack.cloned().ok_or(StackError::InvalidSlot)
    }

    fn store(&mut self, address: SlotAddress, stack: ItemStack) {
        let stack = if stack.is_empty() { ItemStack::air() } else { stack };
        match address.container {
            Container::CreatedOutput => self.created = stack,
            container => {
                if let Some(inventory) = self.inventory_mut(container) {
                    inventory.set(address.slot, stack);
                }
            }
        }

        if address.container != Container::CreatedOutput && !self.applied.touched.contains(&address) {
            self.applied.touched.push(address);
        }
    }
}

fn lock_of(stack: &ItemStack) -> ItemLock {
    stack.data.as_ref().map_or(ItemLock::None, |data| data.lock)
}

fn check_lock(stack: &ItemStack, destination: SlotAddress) -> Result<(), StackError> {
    let allowed = match lock_of(stack) {
        ItemLock::None => true,
        ItemLock::InSlot => stack.is_empty(),
        ItemLock::InInventory => destination.container != Container::Open,
    };
    if allowed { Ok(()) } else { Err(StackError::NotAllowed) }
}

fn remaining(stack: ItemStack, taken: u16) -> ItemStack {
    ItemStack { count: stack.count - taken, ..stack }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::slots::{UI_CURSOR, UI_LARGE_GRID, UI_SMALL_GRID};
    use crate::item::recipe::{Ingredient, RecipeShape};

    const ALL: RequestRules = RequestRules {
        creative: true,
        can_drop: true,
        levels: 0,
        large_grid: false,
        max_stack: &|_| 64,
        open_accepts: None,
        armor_accepts: None,
        ui_accepts: None,
        craft_offer: None,
    };

    const SURVIVAL: RequestRules = RequestRules {
        creative: false,
        can_drop: true,
        levels: 0,
        large_grid: false,
        max_stack: &|_| 64,
        open_accepts: None,
        armor_accepts: None,
        ui_accepts: None,
        craft_offer: None,
    };

    fn stack(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    fn main(slot: usize, inventory: &PlayerInventory) -> SlotRef {
        SlotRef {
            address: SlotAddress::new(Container::Main, slot),
            stack_id: inventory.main().stack_id(slot),
        }
    }

    fn cursor(inventory: &PlayerInventory) -> SlotRef {
        SlotRef {
            address: SlotAddress::new(Container::Ui, UI_CURSOR),
            stack_id: inventory.ui().stack_id(UI_CURSOR),
        }
    }

    fn with_slot(slot: usize, item: ItemStack) -> PlayerInventory {
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(slot, item);
        inventory
    }

    #[test]
    fn take_splits_a_stack_into_the_cursor() {
        let mut inventory = with_slot(0, stack(1, 10));
        let action = StackAction::Take {
            amount: 4,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };

        apply(&mut inventory, &[action], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(0), Some(&stack(1, 6)));
        assert_eq!(inventory.ui().get(UI_CURSOR), Some(&stack(1, 4)));
    }

    #[test]
    fn taking_everything_empties_the_source() {
        let mut inventory = with_slot(0, stack(1, 10));
        let action = StackAction::Take {
            amount: 10,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };

        apply(&mut inventory, &[action], &SURVIVAL).unwrap();

        assert!(inventory.main().get(0).unwrap().is_empty());
        assert_eq!(inventory.main().stack_id(0), 0);
        assert_eq!(inventory.ui().get(UI_CURSOR), Some(&stack(1, 10)));
    }

    #[test]
    fn place_merges_up_to_the_max_stack() {
        let mut inventory = with_slot(3, stack(1, 60));
        inventory.ui_mut().set(UI_CURSOR, stack(1, 10));

        let overflow = StackAction::Place {
            amount: 5,
            source: cursor(&inventory),
            destination: main(3, &inventory),
        };
        assert_eq!(apply(&mut inventory, &[overflow], &SURVIVAL), Err(StackError::StackFull));

        let fits = StackAction::Place {
            amount: 4,
            source: cursor(&inventory),
            destination: main(3, &inventory),
        };
        apply(&mut inventory, &[fits], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(3), Some(&stack(1, 64)));
        assert_eq!(inventory.ui().get(UI_CURSOR), Some(&stack(1, 6)));
    }

    #[test]
    fn place_rejects_a_different_item() {
        let mut inventory = with_slot(3, stack(2, 1));
        inventory.ui_mut().set(UI_CURSOR, stack(1, 10));
        let action = StackAction::Place {
            amount: 1,
            source: cursor(&inventory),
            destination: main(3, &inventory),
        };

        assert_eq!(apply(&mut inventory, &[action], &SURVIVAL), Err(StackError::DifferentItem));
    }

    #[test]
    fn swap_exchanges_both_slots() {
        let mut inventory = with_slot(0, stack(1, 10));
        inventory.ui_mut().set(UI_CURSOR, stack(2, 3));
        let action = StackAction::Swap {
            source: cursor(&inventory),
            destination: main(0, &inventory),
        };

        apply(&mut inventory, &[action], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(0), Some(&stack(2, 3)));
        assert_eq!(inventory.ui().get(UI_CURSOR), Some(&stack(1, 10)));
    }

    #[test]
    fn stack_ids_change_when_a_stack_does() {
        let mut inventory = with_slot(0, stack(1, 10));
        let before = inventory.main().stack_id(0);
        let action = StackAction::Take {
            amount: 1,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };

        apply(&mut inventory, &[action], &SURVIVAL).unwrap();

        assert_ne!(before, 0);
        assert_ne!(inventory.main().stack_id(0), before);
        assert_ne!(inventory.ui().stack_id(UI_CURSOR), 0);
    }

    #[test]
    fn a_stale_stack_id_is_rejected() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut source = main(0, &inventory);
        source.stack_id += 1;
        let action = StackAction::Take {
            amount: 1,
            source,
            destination: cursor(&inventory),
        };

        assert_eq!(apply(&mut inventory, &[action], &SURVIVAL), Err(StackError::StackIdMismatch));
        assert_eq!(inventory.main().get(0), Some(&stack(1, 10)));
    }

    #[test]
    fn a_stale_destination_id_is_rejected() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut destination = cursor(&inventory);
        destination.stack_id = 99;
        let action = StackAction::Take {
            amount: 1,
            source: main(0, &inventory),
            destination,
        };

        assert_eq!(apply(&mut inventory, &[action], &SURVIVAL), Err(StackError::StackIdMismatch));
    }

    #[test]
    fn a_failing_second_action_changes_nothing() {
        let mut inventory = with_slot(0, stack(1, 10));
        let first = StackAction::Take {
            amount: 4,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };
        let second = StackAction::Take {
            amount: 50,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };
        let id = inventory.main().stack_id(0);

        assert_eq!(apply(&mut inventory, &[first, second], &SURVIVAL), Err(StackError::InvalidAmount));

        assert_eq!(inventory.main().get(0), Some(&stack(1, 10)));
        assert_eq!(inventory.main().stack_id(0), id);
        assert!(inventory.ui().get(UI_CURSOR).unwrap().is_empty());
    }

    #[test]
    fn chained_actions_may_reuse_a_touched_slot() {
        let mut inventory = with_slot(0, stack(1, 10));
        let take = StackAction::Take {
            amount: 4,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };
        let put_back = StackAction::Place {
            amount: 4,
            source: SlotRef { stack_id: -1, ..cursor(&inventory) },
            destination: SlotRef { stack_id: -1, ..main(0, &inventory) },
        };

        apply(&mut inventory, &[take, put_back], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(0), Some(&stack(1, 10)));
    }

    #[test]
    fn drops_leave_the_rest_and_report_the_stack() {
        let mut inventory = with_slot(0, stack(1, 10));
        let action = StackAction::Drop {
            amount: 3,
            source: main(0, &inventory),
            randomly: true,
        };

        let applied = apply(&mut inventory, &[action], &SURVIVAL).unwrap();

        assert_eq!(applied.drops, vec![(stack(1, 3), true)]);
        assert_eq!(inventory.main().get(0), Some(&stack(1, 7)));
    }

    fn locked(id: i16, lock: ItemLock) -> ItemStack {
        ItemStack {
            data: Some(Box::new(crate::item::item_data::ItemData::default().locked(lock))),
            ..stack(id, 1)
        }
    }

    #[test]
    fn an_item_locked_in_its_slot_cannot_move_or_drop() {
        let mut inventory = with_slot(0, locked(1, ItemLock::InSlot));
        let take = StackAction::Take {
            amount: 1,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };
        assert_eq!(apply(&mut inventory, &[take], &SURVIVAL), Err(StackError::NotAllowed));
        let drop = StackAction::Drop {
            amount: 1,
            source: main(0, &inventory),
            randomly: false,
        };
        assert_eq!(apply(&mut inventory, &[drop], &SURVIVAL), Err(StackError::NotAllowed));
    }

    #[test]
    fn an_item_locked_in_the_inventory_moves_inside_it_but_cannot_leave() {
        let mut inventory = with_slot(0, locked(1, ItemLock::InInventory));
        let take = StackAction::Take {
            amount: 1,
            source: main(0, &inventory),
            destination: cursor(&inventory),
        };
        assert!(apply(&mut inventory, &[take], &SURVIVAL).is_ok());
        let drop = StackAction::Drop {
            amount: 1,
            source: cursor(&inventory),
            randomly: false,
        };
        assert_eq!(apply(&mut inventory, &[drop], &SURVIVAL), Err(StackError::NotAllowed));
        let mut chest = chest_with(1, stack(2, 1));
        let place = StackAction::Place {
            amount: 1,
            source: cursor(&inventory),
            destination: open(0, &chest),
        };
        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[place], &SURVIVAL), Err(StackError::NotAllowed));
    }

    #[test]
    fn dropping_can_be_forbidden() {
        let mut inventory = with_slot(0, stack(1, 10));
        let action = StackAction::Drop {
            amount: 3,
            source: main(0, &inventory),
            randomly: false,
        };
        let rules = RequestRules { can_drop: false, ..SURVIVAL };

        assert_eq!(apply(&mut inventory, &[action], &rules), Err(StackError::NotAllowed));
    }

    fn ui(slot: usize, inventory: &PlayerInventory) -> SlotRef {
        SlotRef {
            address: SlotAddress::new(Container::Ui, slot),
            stack_id: inventory.ui().stack_id(slot),
        }
    }

    fn grid_recipe(input: i16) -> Recipe {
        Recipe {
            network_id: 1,
            shape: RecipeShape::Shapeless {
                ingredients: vec![Ingredient::Item { id: input, aux: None }],
            },
            output: stack(5, 4),
            priority: 0,
        }
    }

    fn grid_craft(inventory: &PlayerInventory, slot: usize) -> Vec<StackAction> {
        vec![
            StackAction::CraftRecipe { recipe: grid_recipe(1), times: 1 },
            StackAction::Consume {
                amount: 1,
                source: ui(slot, inventory),
            },
            StackAction::Take {
                amount: 4,
                source: SlotRef {
                    address: SlotAddress::new(Container::CreatedOutput, 0),
                    stack_id: 0,
                },
                destination: main(0, inventory),
            },
        ]
    }

    #[test]
    fn a_recipe_craft_consumes_from_the_small_grid_slots() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(UI_SMALL_GRID.start + 3, stack(1, 2));

        let actions = grid_craft(&inventory, UI_SMALL_GRID.start + 3);

        let applied = apply(&mut inventory, &actions, &SURVIVAL).unwrap();

        assert_eq!(inventory.ui().get(UI_SMALL_GRID.start + 3), Some(&stack(1, 1)));
        assert_eq!(inventory.main().get(0), Some(&stack(5, 4)));
        assert!(applied.touched.contains(&SlotAddress::new(Container::Ui, UI_SMALL_GRID.start + 3)));
    }

    #[test]
    fn a_recipe_craft_reads_the_large_grid_only_when_the_rules_say_so() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(UI_LARGE_GRID.start + 8, stack(1, 1));
        let actions = grid_craft(&inventory, UI_LARGE_GRID.start + 8);

        let mut small = inventory.clone();
        assert_eq!(apply(&mut small, &actions, &SURVIVAL), Err(StackError::RecipeMismatch));

        let large = RequestRules { large_grid: true, ..SURVIVAL };
        apply(&mut inventory, &actions, &large).unwrap();
        assert!(inventory.ui().get(UI_LARGE_GRID.start + 8).unwrap().is_empty());
        assert_eq!(inventory.main().get(0), Some(&stack(5, 4)));
    }

    #[test]
    fn items_move_between_the_main_inventory_and_any_ui_slot() {
        let mut inventory = with_slot(0, stack(1, 3));
        let place = StackAction::Place {
            amount: 3,
            source: main(0, &inventory),
            destination: ui(14, &inventory),
        };

        apply(&mut inventory, &[place], &SURVIVAL).unwrap();

        assert_eq!(inventory.ui().get(14), Some(&stack(1, 3)));
        assert!(inventory.main().get(0).unwrap().is_empty());
    }

    #[test]
    fn the_created_output_stays_out_of_the_ui_inventory() {
        let mut inventory = PlayerInventory::new();
        let craft = StackAction::CraftCreative { item: stack(5, 1) };
        apply(&mut inventory, &[craft], &ALL).unwrap();
        assert!(inventory.ui().slots().iter().all(ItemStack::is_empty));
    }

    #[test]
    fn creative_craft_fills_the_output_and_take_moves_it() {
        let mut inventory = PlayerInventory::new();
        let craft = StackAction::CraftCreative { item: stack(5, 1) };
        let take = StackAction::Take {
            amount: 64,
            source: SlotRef {
                address: SlotAddress::new(Container::CreatedOutput, 0),
                stack_id: -1,
            },
            destination: main(2, &inventory),
        };

        let applied = apply(&mut inventory, &[craft, take], &ALL).unwrap();

        assert_eq!(inventory.main().get(2), Some(&stack(5, 64)));
        assert_eq!(applied.touched, vec![SlotAddress::new(Container::Main, 2)]);
    }

    #[test]
    fn a_created_item_replaces_a_different_item_in_the_destination() {
        let mut inventory = with_slot(2, stack(7, 1));
        let craft = StackAction::CraftCreative { item: stack(5, 1) };
        let place = StackAction::Place {
            amount: 64,
            source: SlotRef {
                address: SlotAddress::new(Container::CreatedOutput, 0),
                stack_id: -1,
            },
            destination: main(2, &inventory),
        };

        apply(&mut inventory, &[craft.clone(), place.clone()], &ALL).unwrap();
        assert_eq!(inventory.main().get(2), Some(&stack(5, 64)));

        let mut survival = with_slot(2, stack(7, 1));
        assert_eq!(apply(&mut survival, &[craft, place], &SURVIVAL), Err(StackError::NotAllowed));
    }

    #[test]
    fn creative_craft_clamps_to_the_max_stack() {
        let mut inventory = PlayerInventory::new();
        let rules = RequestRules { max_stack: &|_| 16, ..ALL };
        let craft = StackAction::CraftCreative { item: stack(5, 1) };
        let too_many = StackAction::Take {
            amount: 17,
            source: SlotRef {
                address: SlotAddress::new(Container::CreatedOutput, 0),
                stack_id: 0,
            },
            destination: main(2, &inventory),
        };

        assert_eq!(apply(&mut inventory, &[craft, too_many], &rules), Err(StackError::InvalidAmount));
    }

    #[test]
    fn creative_actions_are_refused_in_survival() {
        let mut inventory = with_slot(0, stack(1, 10));
        let craft = StackAction::CraftCreative { item: stack(5, 1) };
        let destroy = StackAction::Destroy {
            amount: 1,
            source: main(0, &inventory),
        };

        assert_eq!(apply(&mut inventory, &[craft], &SURVIVAL), Err(StackError::NotAllowed));
        assert_eq!(apply(&mut inventory, &[destroy], &SURVIVAL), Err(StackError::NotAllowed));
        assert_eq!(inventory.main().get(0), Some(&stack(1, 10)));
    }

    #[test]
    fn destroy_removes_items_in_creative() {
        let mut inventory = with_slot(0, stack(1, 10));
        let action = StackAction::Destroy {
            amount: 10,
            source: main(0, &inventory),
        };

        apply(&mut inventory, &[action], &ALL).unwrap();

        assert!(inventory.main().get(0).unwrap().is_empty());
    }

    #[test]
    fn out_of_range_slots_are_rejected() {
        let mut inventory = PlayerInventory::new();
        let action = StackAction::Swap {
            source: SlotRef {
                address: SlotAddress::new(Container::Main, 99),
                stack_id: 0,
            },
            destination: cursor(&inventory),
        };

        assert_eq!(apply(&mut inventory, &[action], &SURVIVAL), Err(StackError::InvalidSlot));
    }

    fn chest_with(slot: usize, item: ItemStack) -> Inventory {
        let mut chest = Inventory::new(27);
        chest.set(slot, item);
        chest
    }

    fn open(slot: usize, chest: &Inventory) -> SlotRef {
        SlotRef {
            address: SlotAddress::new(Container::Open, slot),
            stack_id: chest.stack_id(slot),
        }
    }

    #[test]
    fn items_move_from_a_chest_into_the_inventory() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut chest = chest_with(4, stack(1, 20));
        let action = StackAction::Take {
            amount: 20,
            source: open(4, &chest),
            destination: main(0, &inventory),
        };

        let applied = apply_with_open(&mut inventory, Some(&mut chest), &[action], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(0), Some(&stack(1, 30)));
        assert!(chest.get(4).unwrap().is_empty());
        assert_eq!(chest.stack_id(4), 0);
        assert!(applied.touched.contains(&SlotAddress::new(Container::Open, 4)));
        assert!(applied.touched.contains(&SlotAddress::new(Container::Main, 0)));
    }

    #[test]
    fn items_move_from_the_cursor_into_a_chest() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(UI_CURSOR, stack(2, 5));
        let mut chest = Inventory::new(27);
        let action = StackAction::Place {
            amount: 3,
            source: cursor(&inventory),
            destination: open(26, &chest),
        };

        apply_with_open(&mut inventory, Some(&mut chest), &[action], &SURVIVAL).unwrap();

        assert_eq!(chest.get(26), Some(&stack(2, 3)));
        assert_ne!(chest.stack_id(26), 0);
        assert_eq!(inventory.ui().get(UI_CURSOR), Some(&stack(2, 2)));
    }

    #[test]
    fn swapping_with_a_chest_slot_exchanges_both_stacks() {
        let mut inventory = with_slot(3, stack(1, 1));
        let mut chest = chest_with(0, stack(2, 7));
        let action = StackAction::Swap {
            source: main(3, &inventory),
            destination: open(0, &chest),
        };

        apply_with_open(&mut inventory, Some(&mut chest), &[action], &SURVIVAL).unwrap();

        assert_eq!(inventory.main().get(3), Some(&stack(2, 7)));
        assert_eq!(chest.get(0), Some(&stack(1, 1)));
    }

    #[test]
    fn chest_slots_need_an_open_container_and_a_valid_index() {
        let inventory = with_slot(0, stack(1, 10));
        let mut chest = chest_with(0, stack(1, 1));
        let into_chest = |slot| StackAction::Take {
            amount: 1,
            source: main(0, &inventory),
            destination: SlotRef {
                address: SlotAddress::new(Container::Open, slot),
                stack_id: 0,
            },
        };

        assert_eq!(apply(&mut inventory.clone(), &[into_chest(0)], &SURVIVAL), Err(StackError::InvalidSlot));
        assert_eq!(apply_with_open(&mut inventory.clone(), Some(&mut chest), &[into_chest(27)], &SURVIVAL), Err(StackError::InvalidSlot));
    }

    #[test]
    fn a_slot_can_be_named_by_the_request_that_last_changed_it() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut chest = chest_with(0, stack(1, 5));
        let address = SlotAddress::new(Container::Open, 0);
        inventory.remember_request(-3, [(address, chest.stack_id(0))]);
        let by_request = |request_id| StackAction::Take {
            amount: 5,
            source: SlotRef { address, stack_id: request_id },
            destination: main(1, &inventory),
        };

        assert_eq!(
            apply_with_open(&mut inventory.clone(), Some(&mut chest.clone()), &[by_request(-5)], &SURVIVAL),
            Err(StackError::StackIdMismatch)
        );
        assert!(apply_with_open(&mut inventory.clone(), Some(&mut chest), &[by_request(-3)], &SURVIVAL).is_ok());
    }

    #[test]
    fn a_failing_chest_request_changes_neither_side() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut chest = chest_with(0, stack(1, 5));
        chest.set(1, stack(1, 2));
        let chest_id = chest.stack_id(0);
        let valid = StackAction::Take {
            amount: 5,
            source: open(0, &chest),
            destination: cursor(&inventory),
        };
        let stale = StackAction::Take {
            amount: 1,
            source: SlotRef {
                stack_id: chest.stack_id(1) + 1000,
                ..open(1, &chest)
            },
            destination: main(1, &inventory),
        };

        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[valid, stale], &SURVIVAL), Err(StackError::StackIdMismatch));

        assert_eq!(chest.get(0), Some(&stack(1, 5)));
        assert_eq!(chest.stack_id(0), chest_id);
        assert!(inventory.ui().get(UI_CURSOR).unwrap().is_empty());
    }

    #[test]
    fn chest_items_merge_only_with_the_same_item() {
        let mut inventory = with_slot(0, stack(1, 10));
        let mut chest = chest_with(0, stack(2, 5));
        let action = StackAction::Place {
            amount: 1,
            source: main(0, &inventory),
            destination: open(0, &chest),
        };

        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[action], &SURVIVAL), Err(StackError::DifferentItem));
    }

    #[test]
    fn an_open_container_can_refuse_items_per_slot() {
        let only_ones = |slot: usize, item: &ItemStack| slot != 2 && item.id == 1;
        let rules = RequestRules {
            open_accepts: Some(&only_ones),
            ..SURVIVAL
        };
        let mut inventory = with_slot(0, stack(1, 10));
        inventory.main_mut().set(1, stack(5, 10));
        let mut chest = Inventory::new(3);

        let place = |slot: usize, source: usize, inventory: &PlayerInventory, chest: &Inventory| StackAction::Place {
            amount: 1,
            source: main(source, inventory),
            destination: open(slot, chest),
        };

        let wrong_item = place(0, 1, &inventory, &chest);
        let wrong_slot = place(2, 0, &inventory, &chest);
        let fits = place(0, 0, &inventory, &chest);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[wrong_item], &rules), Err(StackError::NotAllowed));
        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[wrong_slot], &rules), Err(StackError::NotAllowed));
        apply_with_open(&mut inventory, Some(&mut chest), &[fits], &rules).unwrap();
        assert_eq!(chest.get(0), Some(&stack(1, 1)));

        let swap = StackAction::Swap {
            source: main(1, &inventory),
            destination: open(0, &chest),
        };
        assert_eq!(apply_with_open(&mut inventory, Some(&mut chest), &[swap], &rules), Err(StackError::NotAllowed));
    }

    #[test]
    fn an_armor_slot_refuses_items_that_do_not_belong_in_it() {
        let helmet_only = |slot: usize, item: &ItemStack| slot == 0 && item.id == 1;
        let rules = RequestRules {
            armor_accepts: Some(&helmet_only),
            ..SURVIVAL
        };
        let mut inventory = with_slot(0, stack(1, 1));
        let place = |slot: usize, inventory: &PlayerInventory| StackAction::Place {
            amount: 1,
            source: main(0, inventory),
            destination: SlotRef {
                address: SlotAddress::new(Container::Armor, slot),
                stack_id: inventory.armor().stack_id(slot),
            },
        };
        let wrong_slot = place(1, &inventory);
        assert_eq!(apply_with_open(&mut inventory, None, &[wrong_slot], &rules), Err(StackError::NotAllowed));
        let right_slot = place(0, &inventory);
        apply_with_open(&mut inventory, None, &[right_slot], &rules).unwrap();
        assert_eq!(inventory.armor().get(0), Some(&stack(1, 1)));
    }

    #[test]
    fn one_piece_can_be_placed_from_a_larger_stack_into_a_single_item_slot() {
        let single = |_: usize, item: &ItemStack| item.count == 1;
        let rules = RequestRules {
            armor_accepts: Some(&single),
            ..SURVIVAL
        };
        let mut inventory = with_slot(0, stack(1, 2));
        let place = |amount: u16, inventory: &PlayerInventory| StackAction::Place {
            amount,
            source: main(0, inventory),
            destination: SlotRef {
                address: SlotAddress::new(Container::Armor, 0),
                stack_id: inventory.armor().stack_id(0),
            },
        };
        let both = place(2, &inventory);
        assert_eq!(apply_with_open(&mut inventory, None, &[both], &rules), Err(StackError::NotAllowed));
        let one = place(1, &inventory);
        apply_with_open(&mut inventory, None, &[one], &rules).unwrap();
        assert_eq!(inventory.armor().get(0), Some(&stack(1, 1)));
        assert_eq!(inventory.main().get(0), Some(&stack(1, 1)));
    }

    const INPUT: i16 = 7;
    const OUTPUT: i16 = 8;
    const MATERIAL: i16 = 9;

    fn offer() -> CraftOffer {
        CraftOffer {
            output: stack(OUTPUT, 1),
            consumed: vec![OfferCost {
                address: SlotAddress::new(Container::Open, 0),
                stack: stack(INPUT, 1),
            }],
            charged: vec![OfferCost {
                address: SlotAddress::new(Container::Open, 1),
                stack: stack(MATERIAL, 2),
            }],
            levels_required: 5,
            levels_spent: 2,
        }
    }

    fn table(material: u16) -> Inventory {
        let mut table = Inventory::new(2);
        table.set(0, stack(INPUT, 1));
        table.set(1, stack(MATERIAL, material));
        table
    }

    fn crafting_request(table: &Inventory, material: u16) -> Vec<StackAction> {
        let created = SlotRef {
            address: SlotAddress::new(Container::CreatedOutput, 0),
            stack_id: 0,
        };
        let mut actions = vec![StackAction::CraftOffer { offer: offer() }, StackAction::Consume { amount: 1, source: open(0, table) }];
        if material > 0 {
            actions.push(StackAction::Consume {
                amount: material,
                source: open(1, table),
            });
        }
        actions.push(StackAction::Take {
            amount: 1,
            source: created,
            destination: open(0, table),
        });
        actions
    }

    fn paying(levels: i32) -> RequestRules<'static> {
        RequestRules { levels, ..SURVIVAL }
    }

    #[test]
    fn an_offer_takes_its_materials_and_hands_over_its_output() {
        let mut inventory = PlayerInventory::new();
        let mut table = table(5);
        let actions = crafting_request(&table, 2);
        let applied = apply_with_open(&mut inventory, Some(&mut table), &actions, &paying(5)).unwrap();
        assert_eq!(table.get(0), Some(&stack(OUTPUT, 1)));
        assert_eq!(table.get(1), Some(&stack(MATERIAL, 3)));
        assert_eq!((applied.levels_spent, applied.offers_crafted), (2, 1));
    }

    #[test]
    fn an_offer_needs_the_levels_it_requires_but_spends_only_its_charge() {
        let mut inventory = PlayerInventory::new();
        let mut short = table(5);
        let actions = crafting_request(&short, 2);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut short), &actions, &paying(4)), Err(StackError::InsufficientLevels));
        assert_eq!(short.slots(), table(5).slots());
        assert!(apply_with_open(&mut inventory, Some(&mut short), &actions, &paying(5)).is_ok());
    }

    #[test]
    fn an_offer_needs_enough_of_the_charged_material_and_the_right_input() {
        let mut inventory = PlayerInventory::new();
        let mut thin = table(1);
        let actions = crafting_request(&thin, 1);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut thin), &actions, &paying(30)), Err(StackError::MissingMaterials));

        let mut swapped = table(5);
        swapped.set(0, stack(INPUT + 10, 1));
        let actions = crafting_request(&swapped, 2);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut swapped), &actions, &paying(30)), Err(StackError::MissingMaterials));

        let mut empty = table(5);
        empty.set(0, ItemStack::air());
        let actions = crafting_request(&empty, 2);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut empty), &actions, &paying(30)), Err(StackError::MissingMaterials));
    }

    #[test]
    fn an_offer_without_an_open_container_is_refused() {
        let mut inventory = PlayerInventory::new();
        let actions = [StackAction::CraftOffer { offer: offer() }];
        assert_eq!(apply(&mut inventory, &actions, &paying(30)), Err(StackError::InvalidSlot));
    }

    #[test]
    fn creative_players_pay_neither_levels_nor_the_charged_material() {
        let mut inventory = PlayerInventory::new();
        let mut table = table(0);
        let actions = crafting_request(&table, 0);
        let applied = apply_with_open(&mut inventory, Some(&mut table), &actions, &ALL).unwrap();
        assert_eq!(table.get(0), Some(&stack(OUTPUT, 1)));
        assert_eq!((applied.levels_spent, applied.offers_crafted), (0, 1));
    }

    #[test]
    fn the_materials_must_be_taken_exactly_as_the_offer_states() {
        let mut inventory = PlayerInventory::new();
        let mut taken = table(5);
        let mut actions = crafting_request(&taken, 3);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut taken), &actions, &paying(30)), Err(StackError::RecipeMismatch));
        actions.remove(2);
        assert_eq!(apply_with_open(&mut inventory, Some(&mut taken), &actions, &paying(30)), Err(StackError::RecipeMismatch));
        assert_eq!(taken.slots(), table(5).slots());
    }

    #[test]
    fn the_output_cannot_be_kept_without_taking_it() {
        let mut inventory = PlayerInventory::new();
        let mut table = table(5);
        let mut actions = crafting_request(&table, 2);
        actions.pop();
        assert_eq!(apply_with_open(&mut inventory, Some(&mut table), &actions, &paying(30)), Err(StackError::RecipeMismatch));
    }

    #[test]
    fn a_second_craft_in_one_request_is_refused() {
        let mut inventory = PlayerInventory::new();
        let mut table = table(5);
        let actions = [StackAction::CraftOffer { offer: offer() }, StackAction::CraftOffer { offer: offer() }];
        assert_eq!(apply_with_open(&mut inventory, Some(&mut table), &actions, &paying(30)), Err(StackError::InvalidAmount));
    }

    const ANVIL_BASE: usize = 1;
    const ANVIL_MATERIAL: usize = 2;

    fn anvil_offer(ui: &Inventory, rename: Option<&str>, creative: bool, _levels: i32) -> Option<CraftOffer> {
        let base = ui.get(ANVIL_BASE).filter(|stack| !stack.is_empty())?;
        let material = ui.get(ANVIL_MATERIAL).filter(|stack| !stack.is_empty())?;
        let cost = if creative { 0 } else { rename.map_or(3, |name| name.len() as i32) };
        Some(CraftOffer {
            output: stack(OUTPUT, 1),
            consumed: vec![
                OfferCost {
                    address: SlotAddress::new(Container::Ui, ANVIL_BASE),
                    stack: base.clone(),
                },
                OfferCost {
                    address: SlotAddress::new(Container::Ui, ANVIL_MATERIAL),
                    stack: ItemStack { count: 1, ..material.clone() },
                },
            ],
            charged: Vec::new(),
            levels_required: cost,
            levels_spent: cost,
        })
    }

    fn anvil_inventory(material: u16) -> PlayerInventory {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(ANVIL_BASE, stack(INPUT, 1));
        inventory.ui_mut().set(ANVIL_MATERIAL, stack(MATERIAL, material));
        inventory
    }

    fn anvil_request(inventory: &PlayerInventory, rename: Option<&str>) -> Vec<StackAction> {
        let created = SlotRef {
            address: SlotAddress::new(Container::CreatedOutput, 0),
            stack_id: 0,
        };
        vec![
            StackAction::CraftAnvil { rename: rename.map(str::to_owned) },
            StackAction::Consume {
                amount: 1,
                source: ui(ANVIL_BASE, inventory),
            },
            StackAction::Consume {
                amount: 1,
                source: ui(ANVIL_MATERIAL, inventory),
            },
            StackAction::Take {
                amount: 1,
                source: created,
                destination: main(0, inventory),
            },
        ]
    }

    fn anvil_rules(levels: i32, creative: bool) -> RequestRules<'static> {
        RequestRules {
            creative,
            levels,
            craft_offer: Some(&anvil_offer),
            ..SURVIVAL
        }
    }

    fn ui_offer() -> CraftOffer {
        CraftOffer {
            output: stack(OUTPUT, 1),
            consumed: vec![OfferCost {
                address: SlotAddress::new(Container::Ui, 14),
                stack: stack(INPUT, 1),
            }],
            charged: vec![OfferCost {
                address: SlotAddress::new(Container::Ui, 15),
                stack: stack(MATERIAL, 2),
            }],
            levels_required: 5,
            levels_spent: 2,
        }
    }

    #[test]
    fn an_offer_can_take_its_materials_from_ui_slots() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(14, stack(INPUT, 1));
        inventory.ui_mut().set(15, stack(MATERIAL, 5));
        let created = SlotRef {
            address: SlotAddress::new(Container::CreatedOutput, 0),
            stack_id: 0,
        };
        let actions = [
            StackAction::CraftOffer { offer: ui_offer() },
            StackAction::Consume {
                amount: 1,
                source: ui(14, &inventory),
            },
            StackAction::Consume {
                amount: 2,
                source: ui(15, &inventory),
            },
            StackAction::Take {
                amount: 1,
                source: created,
                destination: main(0, &inventory),
            },
        ];

        let applied = apply(&mut inventory, &actions, &paying(5)).unwrap();

        assert_eq!(inventory.main().get(0), Some(&stack(OUTPUT, 1)));
        assert!(inventory.ui().get(14).unwrap().is_empty());
        assert_eq!(inventory.ui().get(15), Some(&stack(MATERIAL, 3)));
        assert_eq!((applied.levels_spent, applied.offers_crafted), (2, 1));
        assert!(applied.touched.contains(&SlotAddress::new(Container::Ui, 14)));
    }

    #[test]
    fn a_ui_offer_needs_its_materials_in_the_ui_slots() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(14, stack(INPUT, 1));
        let actions = [StackAction::CraftOffer { offer: ui_offer() }];
        assert_eq!(apply(&mut inventory, &actions, &paying(30)), Err(StackError::MissingMaterials));
    }

    #[test]
    fn an_anvil_craft_consumes_both_inputs_and_charges_the_evaluated_cost() {
        let mut inventory = anvil_inventory(4);
        let actions = anvil_request(&inventory, Some("four"));
        let applied = apply(&mut inventory, &actions, &anvil_rules(10, false)).unwrap();
        assert_eq!(inventory.main().get(0), Some(&stack(OUTPUT, 1)));
        assert!(inventory.ui().get(ANVIL_BASE).unwrap().is_empty());
        assert_eq!(inventory.ui().get(ANVIL_MATERIAL), Some(&stack(MATERIAL, 3)));
        assert_eq!((applied.levels_spent, applied.offers_crafted), (4, 1));
    }

    #[test]
    fn an_anvil_craft_without_a_rename_is_evaluated_without_one() {
        let mut inventory = anvil_inventory(1);
        let actions = anvil_request(&inventory, None);
        let applied = apply(&mut inventory, &actions, &anvil_rules(10, false)).unwrap();
        assert_eq!(applied.levels_spent, 3);
    }

    #[test]
    fn an_anvil_craft_the_evaluator_rejects_changes_nothing() {
        let mut inventory = anvil_inventory(0);
        let actions = anvil_request(&inventory, None);
        assert_eq!(apply(&mut inventory, &actions, &anvil_rules(10, false)), Err(StackError::RecipeMismatch));
        assert_eq!(inventory.ui().get(ANVIL_BASE), Some(&stack(INPUT, 1)));
        assert!(inventory.main().get(0).unwrap().is_empty());
    }

    #[test]
    fn an_anvil_craft_needs_the_levels_the_evaluator_asks_for() {
        let mut inventory = anvil_inventory(4);
        let actions = anvil_request(&inventory, Some("four"));
        assert_eq!(apply(&mut inventory, &actions, &anvil_rules(3, false)), Err(StackError::InsufficientLevels));
    }

    #[test]
    fn creative_anvil_crafts_still_consume_both_inputs_but_charge_nothing() {
        let mut inventory = anvil_inventory(4);
        let actions = anvil_request(&inventory, Some("four"));
        let applied = apply(&mut inventory, &actions, &anvil_rules(0, true)).unwrap();
        assert_eq!(inventory.main().get(0), Some(&stack(OUTPUT, 1)));
        assert_eq!(inventory.ui().get(ANVIL_MATERIAL), Some(&stack(MATERIAL, 3)));
        assert_eq!((applied.levels_spent, applied.offers_crafted), (0, 1));
    }

    #[test]
    fn an_anvil_craft_needs_an_evaluator() {
        let mut inventory = anvil_inventory(4);
        let actions = anvil_request(&inventory, None);
        assert_eq!(apply(&mut inventory, &actions, &paying(30)), Err(StackError::NotAllowed));
    }
}
