use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::furnace_component::{FurnaceComponent, FurnaceType};
use crate::block::state::block_state::BlockState;
use crate::inventory::Inventory;
use crate::inventory::InventoryActivity;
use crate::inventory::block_window::{self, BlockWindow};
use crate::inventory::window::{Window, WindowBehavior, WindowBehaviors, WindowOf};
use crate::item::item_stack::ItemStack;
use crate::item::smelting::{SmeltGroup, SmeltingTable};
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::player::persistence::{restore_slots, stored_slots};
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::{Activation, ActiveBlockEntities, BlockEntityBehavior, BlockEntityBehaviors, BlockEntityChanges, BlockEntityContext, BlockEntityOutcome, BlockEntityState};
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::ContainerSetDataPacket;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Entity, Mut, World};
use chorus_vanilla_data::window_kind;
use std::any::Any;
use std::sync::Arc;

pub const FURNACE_SLOTS: usize = 3;
pub const INPUT_SLOT: usize = 0;
pub const FUEL_SLOT: usize = 1;
pub const OUTPUT_SLOT: usize = 2;

const FURNACE_ENTITY_IDS: [&str; 3] = ["Furnace", "BlastFurnace", "Smoker"];

const DATA_COOK_TIME: i32 = 0;
const DATA_BURN_TIME: i32 = 1;
const DATA_BURN_DURATION: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FurnaceKind {
    Furnace,
    BlastFurnace,
    Smoker,
}

impl FurnaceKind {
    pub const fn from_type(kind: FurnaceType) -> Self {
        match kind {
            FurnaceType::Furnace => Self::Furnace,
            FurnaceType::Blast => Self::BlastFurnace,
            FurnaceType::Smoker => Self::Smoker,
        }
    }

    pub fn cook_ticks(self) -> i16 {
        match self {
            Self::Furnace => 200,
            Self::BlastFurnace | Self::Smoker => 100,
        }
    }

    pub fn container_type(self) -> ContainerType {
        match self {
            Self::Furnace => ContainerType::Furnace,
            Self::BlastFurnace => ContainerType::BlastFurnace,
            Self::Smoker => ContainerType::Smoker,
        }
    }

    pub fn smelts(self, group: SmeltGroup) -> bool {
        match self {
            Self::Furnace => true,
            Self::BlastFurnace => group == SmeltGroup::Ore,
            Self::Smoker => group == SmeltGroup::Food,
        }
    }

    pub fn slot_container(self, slot: usize) -> Option<ContainerEnumName> {
        match slot {
            INPUT_SLOT => Some(match self {
                Self::Furnace => ContainerEnumName::FurnaceIngredientContainer,
                Self::BlastFurnace => ContainerEnumName::BlastFurnaceIngredientContainer,
                Self::Smoker => ContainerEnumName::SmokerIngredientContainer,
            }),
            FUEL_SLOT => Some(ContainerEnumName::FurnaceFuelContainer),
            OUTPUT_SLOT => Some(ContainerEnumName::FurnaceResultContainer),
            _ => None,
        }
    }

    pub fn slot_of(self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        let index = (INPUT_SLOT..FURNACE_SLOTS).find(|index| self.slot_container(*index).is_some_and(|known| std::mem::discriminant(&known) == std::mem::discriminant(container)))?;

        (slot == 0 || slot == index).then_some(index)
    }
}

pub fn furnace_block(blocks: &BlockRegistry, block_id: BlockId) -> Option<(FurnaceKind, bool)> {
    let component = blocks.component::<FurnaceComponent>(block_id)?;
    Some((FurnaceKind::from_type(component.kind), component.lit))
}

#[cfg(test)]
pub fn furnace_block_id(blocks: &BlockRegistry, kind: FurnaceKind, lit: bool) -> Option<BlockId> {
    blocks
        .permutations()
        .filter_map(|permutation| blocks.component::<FurnaceComponent>(BlockId(permutation.get_hash())))
        .find(|component| FurnaceKind::from_type(component.kind) == kind)
        .and_then(|component| blocks.get_block_id(component.identifier(lit)))
}

fn block_variant(blocks: &BlockRegistry, block_id: BlockId, lit: bool) -> Option<BlockId> {
    let identifier = blocks.component::<FurnaceComponent>(block_id)?.identifier(lit);
    let permutation = blocks.get_permutation(block_id)?;
    let states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (&**name, value.clone())).collect();

    blocks.get_block_id_with_states(identifier, &states)
}

pub fn accepts(kind: FurnaceKind, table: &SmeltingTable, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        INPUT_SLOT => table.recipe(stack.id).is_some_and(|recipe| kind.smelts(recipe.group)),
        FUEL_SLOT => table.fuel(stack.id).is_some(),
        _ => false,
    }
}

#[derive(Clone)]
pub struct FurnaceState {
    pub slots: Inventory,
    pub burn_time: i16,
    pub burn_duration: i16,
    pub cook_time: i16,
    pub stored_experience: i32,
    cook_item: i16,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self::new()
    }
}

impl FurnaceState {
    pub fn new() -> Self {
        Self {
            slots: Inventory::new(FURNACE_SLOTS),
            burn_time: 0,
            burn_duration: 0,
            cook_time: 0,
            stored_experience: 0,
            cook_item: 0,
        }
    }

    fn smelted_experience(recipes: &RecipeRegistry, stack: &ItemStack) -> i32 {
        round_experience(recipes.smelting().experience(stack.id) * f32::from(stack.count), rand::random())
    }

    fn withdraw_stored_experience(&mut self) -> i32 {
        round_experience(std::mem::take(&mut self.stored_experience) as f32 / STORED_EXPERIENCE_SCALE, rand::random())
    }

    pub fn is_lit(&self) -> bool {
        self.burn_time > 0
    }

    fn stack(&self, slot: usize) -> ItemStack {
        self.slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
    }

    fn has_room_for(&self, output: &ItemStack, max_stack: &dyn Fn(i16) -> u16) -> bool {
        let held = self.stack(OUTPUT_SLOT);
        held.is_empty() || (held.is_same(output) && held.count + output.count <= max_stack(held.id))
    }

    fn ignite(&mut self, table: &SmeltingTable) -> bool {
        let fuel_stack = self.stack(FUEL_SLOT);
        let Some(fuel) = (!fuel_stack.is_empty()).then(|| table.fuel(fuel_stack.id)).flatten() else {
            return false;
        };

        let ticks = i16::try_from(fuel.ticks).unwrap_or(i16::MAX);
        self.burn_time = ticks;
        self.burn_duration = ticks;
        let left = match (&fuel.remainder, fuel_stack.count) {
            (Some(remainder), 1) => remainder.clone(),
            _ => ItemStack {
                count: fuel_stack.count - 1,
                ..fuel_stack
            },
        };
        self.slots.set(FUEL_SLOT, left);
        true
    }

    fn finish(&mut self, output: &ItemStack) {
        let input = self.stack(INPUT_SLOT);
        self.slots.set(
            INPUT_SLOT,
            ItemStack {
                count: input.count.saturating_sub(1),
                ..input
            },
        );

        let held = self.stack(OUTPUT_SLOT);
        let produced = if held.is_empty() {
            output.clone()
        } else {
            ItemStack {
                count: held.count + output.count,
                ..held
            }
        };
        self.slots.set(OUTPUT_SLOT, produced);
    }

    pub fn can_ignite(&self, kind: FurnaceKind, table: &SmeltingTable, max_stack: &dyn Fn(i16) -> u16) -> bool {
        let input = self.stack(INPUT_SLOT);
        let fuel = self.stack(FUEL_SLOT);
        let smeltable = (!input.is_empty())
            .then(|| table.recipe(input.id))
            .flatten()
            .is_some_and(|recipe| kind.smelts(recipe.group) && self.has_room_for(&recipe.output, max_stack));
        smeltable && !fuel.is_empty() && table.fuel(fuel.id).is_some()
    }

    pub fn advance(&mut self, kind: FurnaceKind, table: &SmeltingTable, max_stack: &dyn Fn(i16) -> u16) -> BlockEntityChanges {
        let before = (self.burn_time, self.burn_duration, self.cook_time);
        let mut items = false;
        self.burn_time = (self.burn_time - 1).max(0);

        let input = self.stack(INPUT_SLOT);
        let recipe = (!input.is_empty()).then(|| table.recipe(input.id)).flatten().filter(|recipe| kind.smelts(recipe.group));
        match recipe {
            Some(recipe) if self.has_room_for(&recipe.output, max_stack) => {
                if self.cook_item != input.id {
                    self.cook_item = input.id;
                    self.cook_time = 0;
                }
                if self.burn_time == 0 {
                    items |= self.ignite(table);
                }
                if self.is_lit() {
                    self.cook_time += 1;
                    if self.cook_time >= kind.cook_ticks() {
                        self.cook_time = 0;
                        self.finish(&recipe.output);
                        items = true;
                    }
                } else {
                    self.cook_time = (self.cook_time - 2).max(0);
                }
            }
            Some(_) if !self.is_lit() => self.cook_time = (self.cook_time - 2).max(0),
            Some(_) => {}
            None => self.cook_time = 0,
        }
        if !self.is_lit() {
            self.burn_duration = 0;
        }

        BlockEntityChanges {
            items,
            progress: before != (self.burn_time, self.burn_duration, self.cook_time),
        }
    }
}

const STORED_EXPERIENCE_SCALE: f32 = 100.0;

pub fn round_experience(amount: f32, roll: f32) -> i32 {
    if !amount.is_finite() || amount <= 0.0 {
        return 0;
    }
    let ceil = amount.ceil();
    amount as i32 + i32::from(amount != ceil && ceil - amount <= roll)
}

pub fn furnace_to_nbt(mut tag: nbtx::Compound, state: &FurnaceState, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    tag.insert("BurnTime".into(), nbtx::Value::Short(state.burn_time));
    tag.insert("BurnDuration".into(), nbtx::Value::Short(state.burn_duration));
    tag.insert("CookTime".into(), nbtx::Value::Short(state.cook_time));
    tag.insert("StoredXPInt".into(), nbtx::Value::Int(state.stored_experience));
    tag.insert("Items".into(), slots_to_nbt(&stored_slots(&state.slots, items, blocks)));
    nbtx::Value::Compound(tag)
}

fn short_of(tag: &nbtx::Compound, key: &str) -> i16 {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Short(value)) => (*value).max(0),
        _ => 0,
    }
}

fn stored_experience_of(tag: &nbtx::Compound) -> i32 {
    match tag.get(b"StoredXPInt".as_slice()) {
        Some(nbtx::Value::Int(value)) => (*value).max(0),
        _ => i32::from(short_of(tag, "StoredXP")),
    }
}

pub fn furnace_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry, resolve: &dyn Fn(&nbtx::Compound) -> Option<i32>) -> FurnaceState {
    let mut state = FurnaceState::new();
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut state.slots, items, resolve);
        state.burn_time = short_of(tag, "BurnTime");
        state.burn_duration = short_of(tag, "BurnDuration").max(state.burn_time);
        state.cook_time = short_of(tag, "CookTime");
        state.stored_experience = stored_experience_of(tag);
        state.cook_item = state.slots.get(INPUT_SLOT).map_or(0, |stack| stack.id);
    }
    state
}

impl BlockEntityState for FurnaceState {
    fn tick(&mut self, ctx: &BlockEntityContext) -> BlockEntityOutcome {
        let Some((kind, lit_block)) = furnace_block(ctx.blocks, ctx.block_id) else {
            return BlockEntityOutcome::default();
        };
        let changed = self.advance(kind, ctx.recipes.smelting(), &|id| ctx.items.max_stack_size(id));
        let replace_block = (self.is_lit() != lit_block).then(|| block_variant(ctx.blocks, ctx.block_id, self.is_lit())).flatten();
        BlockEntityOutcome {
            dirty: changed.items,
            replace_block,
            changed,
            sounds: Vec::new(),
        }
    }

    fn is_active(&self) -> bool {
        self.is_lit()
    }

    fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value {
        let base = ctx
            .blocks
            .component::<BlockEntityComponent>(ctx.block_id)
            .map_or_else(nbtx::Compound::new, |component| component.base_tag(ctx.position.x, ctx.position.y, ctx.position.z));
        furnace_to_nbt(base, self, ctx.items, ctx.blocks)
    }

    fn drops(&self) -> Vec<ItemStack> {
        self.slots.slots().iter().filter(|stack| !stack.is_empty()).cloned().collect()
    }

    fn experience_on_take(&mut self, recipes: &RecipeRegistry, slot: usize, taken: &ItemStack) -> i32 {
        if slot != OUTPUT_SLOT {
            return 0;
        }
        Self::smelted_experience(recipes, taken) + self.withdraw_stored_experience()
    }

    fn sync_from_nbt(&mut self, nbt: &nbtx::Value) {
        if let nbtx::Value::Compound(tag) = nbt {
            self.stored_experience = stored_experience_of(tag);
        }
    }

    fn experience_on_break(&mut self, recipes: &RecipeRegistry) -> i32 {
        let output = self.stack(OUTPUT_SLOT);
        let smelted = if output.is_empty() { 0 } else { Self::smelted_experience(recipes, &output) };
        smelted + self.withdraw_stored_experience()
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

pub struct FurnaceBehavior;

impl BlockEntityBehavior for FurnaceBehavior {
    fn activation(&self) -> Activation {
        Activation::WhileActive
    }

    fn create(&self, nbt: Option<&nbtx::Value>, ctx: &BlockEntityContext) -> Box<dyn BlockEntityState> {
        Box::new(nbt.map_or_else(FurnaceState::new, |nbt| furnace_from_nbt(nbt, ctx.items, &|tag| ctx.level.resolve_block_tag(ctx.dimension, tag))))
    }

    fn nbt_is_active(&self, nbt: &nbtx::Value, ctx: &BlockEntityContext) -> bool {
        let nbtx::Value::Compound(tag) = nbt else { return false };
        if short_of(tag, "BurnTime") > 0 {
            return true;
        }
        furnace_block(ctx.blocks, ctx.block_id).is_some_and(|(kind, _)| {
            furnace_from_nbt(nbt, ctx.items, &|tag| ctx.level.resolve_block_tag(ctx.dimension, tag)).can_ignite(kind, ctx.recipes.smelting(), &|id| ctx.items.max_stack_size(id))
        })
    }
}

fn slot_packet(window: ContainerID, kind: FurnaceKind, inventory: &Inventory, slot: usize) -> Option<BedrockProtocol> {
    let container = kind.slot_container(slot)?;
    let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
    Some(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName { container, dynamic_id: None }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot))),
        }
        .into(),
    ))
}

pub struct FurnaceWindow {
    kind: FurnaceKind,
}

impl FurnaceWindow {
    pub const fn new(kind: FurnaceKind) -> Self {
        Self { kind }
    }
}

fn taken_from<'a>(before: &'a Inventory, after: &'a Inventory) -> impl Iterator<Item = (usize, ItemStack)> + 'a {
    (0..before.size()).filter_map(|slot| {
        let held = before.get(slot).filter(|stack| !stack.is_empty())?;
        let left = after.get(slot).filter(|stack| stack.id == held.id).map_or(0, |stack| stack.count);
        (left < held.count).then(|| {
            (
                slot,
                ItemStack {
                    count: held.count - left,
                    ..held.clone()
                },
            )
        })
    })
}

fn take_experience(world: &mut World, window: Entity, edited: &Inventory) -> i32 {
    let (Some(BlockWindow(key)), Some(before)) = (world.get::<BlockWindow>(window).copied(), block_window::stored_inventory(world, window)) else {
        return 0;
    };
    world.resource_scope(|world, mut store: Mut<ActiveBlockEntities>| {
        let recipes = world.resource::<RecipeRegistry>();
        taken_from(&before, edited)
            .filter_map(|(slot, taken)| Some(store.state_of_mut(&key)?.experience_on_take(recipes, slot, &taken)))
            .sum()
    })
}

impl WindowBehavior for FurnaceWindow {
    fn container_type(&self) -> ContainerType {
        self.kind.container_type()
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        self.kind.slot_of(container, slot)
    }

    fn accepts(&self, _items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        accepts(self.kind, recipes.smelting(), slot, stack)
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (INPUT_SLOT..FURNACE_SLOTS).filter_map(|slot| slot_packet(window, self.kind, inventory, slot)).collect()
    }

    fn data_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        let (Some(open), Some(BlockWindow(key))) = (world.get::<Window>(window), world.get::<BlockWindow>(window)) else {
            return Vec::new();
        };
        let Some(furnace) = world.resource::<ActiveBlockEntities>().state::<FurnaceState>(key) else {
            return Vec::new();
        };
        [(DATA_COOK_TIME, furnace.cook_time), (DATA_BURN_TIME, furnace.burn_time), (DATA_BURN_DURATION, furnace.burn_duration)]
            .into_iter()
            .map(|(id, value)| {
                BedrockProtocol::ContainerSetDataPacket(
                    ContainerSetDataPacket {
                        container_id: open.id,
                        id,
                        value: i32::from(value),
                    }
                    .into(),
                )
            })
            .collect()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        block_window::open_stored(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::stored_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        let experience = take_experience(world, window, &edited);
        let viewer = world.get::<WindowOf>(window).map(|viewer| viewer.0);
        block_window::commit_stored(world, window, edited);
        if let (Some(entity), true) = (viewer, experience > 0) {
            world.write_message(InventoryActivity::ExperienceEarned { entity, amount: experience });
        }
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

pub struct FurnacePlugin;

impl Plugin for FurnacePlugin {
    fn build(&self, app: &mut App) {
        let behavior: Arc<dyn BlockEntityBehavior> = Arc::new(FurnaceBehavior);
        let mut behaviors = app.world_mut().resource_mut::<BlockEntityBehaviors>();
        for id in FURNACE_ENTITY_IDS {
            behaviors.register(id, behavior.clone());
        }
        let mut windows = app.world_mut().resource_mut::<WindowBehaviors>();
        for (window, kind) in [
            (window_kind::FURNACE, FurnaceKind::Furnace),
            (window_kind::BLAST_FURNACE, FurnaceKind::BlastFurnace),
            (window_kind::SMOKER, FurnaceKind::Smoker),
        ] {
            windows.register(window, Arc::new(FurnaceWindow::new(kind)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::smelting::{Fuel, SmeltingRecipe};
    use crate::level::level::resolve_block_tag;

    const IRON_ORE: i16 = 1;
    const IRON: i16 = 2;
    const BEEF: i16 = 3;
    const STEAK: i16 = 4;
    const SAND: i16 = 5;
    const GLASS: i16 = 6;
    const COAL: i16 = 7;
    const STICK: i16 = 8;
    const LAVA: i16 = 9;
    const BUCKET: i16 = 10;

    fn stack(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    fn table() -> SmeltingTable {
        let mut table = SmeltingTable::default();
        for (input, output, group) in [(IRON_ORE, IRON, SmeltGroup::Ore), (BEEF, STEAK, SmeltGroup::Food), (SAND, GLASS, SmeltGroup::Misc)] {
            table.insert_recipe(input, SmeltingRecipe { group, output: stack(output, 1) });
        }
        table.insert_fuel(COAL, Fuel { ticks: 1600, remainder: None });
        table.insert_fuel(STICK, Fuel { ticks: 100, remainder: None });
        table.insert_fuel(
            LAVA,
            Fuel {
                ticks: 20000,
                remainder: Some(stack(BUCKET, 1)),
            },
        );
        table
    }

    fn loaded(input: ItemStack, fuel: ItemStack) -> FurnaceState {
        let mut state = FurnaceState::new();
        state.slots.set(INPUT_SLOT, input);
        state.slots.set(FUEL_SLOT, fuel);
        state
    }

    fn run(state: &mut FurnaceState, kind: FurnaceKind, ticks: usize) {
        let table = table();
        for _ in 0..ticks {
            state.advance(kind, &table, &|_| 64);
        }
    }

    fn count(state: &FurnaceState, slot: usize) -> u16 {
        state.stack(slot).count
    }

    #[test]
    fn an_unlit_furnace_can_ignite_only_with_matching_input_fuel_and_room() {
        let table = table();
        let can_ignite = |state: &FurnaceState, kind| state.can_ignite(kind, &table, &|_| 64);

        assert!(can_ignite(&loaded(stack(IRON_ORE, 1), stack(COAL, 1)), FurnaceKind::Furnace));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), stack(COAL, 1)), FurnaceKind::Smoker));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), ItemStack::default()), FurnaceKind::Furnace));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), stack(IRON_ORE, 1)), FurnaceKind::Furnace));

        let mut full = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        full.slots.set(OUTPUT_SLOT, stack(GLASS, 1));
        assert!(!can_ignite(&full, FurnaceKind::Furnace));
    }

    #[test]
    fn a_furnace_smelts_an_item_in_two_hundred_ticks() {
        let mut state = loaded(stack(IRON_ORE, 2), stack(COAL, 1));

        run(&mut state, FurnaceKind::Furnace, 199);
        assert_eq!(count(&state, OUTPUT_SLOT), 0);
        assert!(state.is_lit());
        assert_eq!(count(&state, FUEL_SLOT), 0);

        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.stack(OUTPUT_SLOT), stack(IRON, 1));
        assert_eq!(count(&state, INPUT_SLOT), 1);
        assert_eq!(state.cook_time, 0);
    }

    #[test]
    fn blast_furnaces_and_smokers_cook_twice_as_fast_but_only_their_group() {
        let mut blast = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut blast, FurnaceKind::BlastFurnace, 100);
        assert_eq!(count(&blast, OUTPUT_SLOT), 1);

        let mut refused = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut refused, FurnaceKind::BlastFurnace, 300);
        assert_eq!(count(&refused, OUTPUT_SLOT), 0);
        assert!(!refused.is_lit());
        assert_eq!(count(&refused, FUEL_SLOT), 1);

        let mut smoker = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut smoker, FurnaceKind::Smoker, 100);
        assert_eq!(smoker.stack(OUTPUT_SLOT), stack(STEAK, 1));

        let mut sand = loaded(stack(SAND, 1), stack(COAL, 1));
        run(&mut sand, FurnaceKind::Smoker, 300);
        assert_eq!(count(&sand, OUTPUT_SLOT), 0);
    }

    #[test]
    fn fuel_burns_for_its_duration_and_the_next_piece_is_taken_when_it_runs_out() {
        let mut state = loaded(stack(IRON_ORE, 5), stack(STICK, 2));

        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!((state.burn_time, state.burn_duration), (100, 100));
        assert_eq!(count(&state, FUEL_SLOT), 1);

        run(&mut state, FurnaceKind::Furnace, 100);
        assert_eq!(count(&state, FUEL_SLOT), 0);
        assert_eq!(state.burn_duration, 100);
        assert!(state.is_lit());

        run(&mut state, FurnaceKind::Furnace, 120);
        assert!(!state.is_lit());
        assert_eq!(state.burn_duration, 0);
        assert_eq!(count(&state, OUTPUT_SLOT), 1);
    }

    #[test]
    fn a_furnace_without_fuel_or_input_does_nothing() {
        let mut no_fuel = loaded(stack(IRON_ORE, 1), ItemStack::air());
        run(&mut no_fuel, FurnaceKind::Furnace, 50);
        assert_eq!((no_fuel.burn_time, no_fuel.cook_time), (0, 0));

        let mut no_input = loaded(ItemStack::air(), stack(COAL, 1));
        run(&mut no_input, FurnaceKind::Furnace, 50);
        assert_eq!(count(&no_input, FUEL_SLOT), 1);

        let mut not_fuel = loaded(stack(IRON_ORE, 1), stack(IRON, 4));
        run(&mut not_fuel, FurnaceKind::Furnace, 50);
        assert!(!not_fuel.is_lit());
    }

    #[test]
    fn a_full_or_different_output_stops_smelting() {
        let mut full = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        full.slots.set(OUTPUT_SLOT, stack(IRON, 64));
        run(&mut full, FurnaceKind::Furnace, 300);
        assert_eq!(count(&full, INPUT_SLOT), 1);
        assert_eq!(count(&full, FUEL_SLOT), 1);

        let mut other = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        other.slots.set(OUTPUT_SLOT, stack(GLASS, 1));
        run(&mut other, FurnaceKind::Furnace, 300);
        assert_eq!(count(&other, INPUT_SLOT), 1);

        let mut stacking = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        stacking.slots.set(OUTPUT_SLOT, stack(IRON, 10));
        run(&mut stacking, FurnaceKind::Furnace, 200);
        assert_eq!(count(&stacking, OUTPUT_SLOT), 11);
    }

    #[test]
    fn changing_the_input_resets_the_progress() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut state, FurnaceKind::Furnace, 150);
        assert_eq!(state.cook_time, 150);

        state.slots.set(INPUT_SLOT, stack(SAND, 1));
        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.cook_time, 1);

        state.slots.set(INPUT_SLOT, ItemStack::air());
        run(&mut state, FurnaceKind::Furnace, 1);
        assert_eq!(state.cook_time, 0);
    }

    #[test]
    fn progress_cools_down_when_the_fire_is_out() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(STICK, 1));
        run(&mut state, FurnaceKind::Furnace, 101);
        assert_eq!(state.cook_time, 98);
        assert!(!state.is_lit());

        run(&mut state, FurnaceKind::Furnace, 10);
        assert_eq!(state.cook_time, 78);
    }

    #[test]
    fn burning_a_container_fuel_leaves_the_container_behind() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(LAVA, 1));
        run(&mut state, FurnaceKind::Furnace, 1);

        assert_eq!(state.stack(FUEL_SLOT), stack(BUCKET, 1));
        assert!(state.is_lit());
    }

    #[test]
    fn only_smeltable_inputs_and_fuels_are_accepted() {
        let table = table();
        assert!(accepts(FurnaceKind::Furnace, &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(!accepts(FurnaceKind::BlastFurnace, &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(accepts(FurnaceKind::Smoker, &table, INPUT_SLOT, &stack(BEEF, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, INPUT_SLOT, &stack(COAL, 1)));
        assert!(accepts(FurnaceKind::Furnace, &table, FUEL_SLOT, &stack(COAL, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, FUEL_SLOT, &stack(SAND, 1)));
        assert!(!accepts(FurnaceKind::Furnace, &table, OUTPUT_SLOT, &stack(GLASS, 1)));
    }

    #[test]
    fn container_names_map_onto_furnace_slots() {
        let kind = FurnaceKind::BlastFurnace;
        assert_eq!(kind.slot_of(&ContainerEnumName::BlastFurnaceIngredientContainer, 0), Some(INPUT_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceFuelContainer, 1), Some(FUEL_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceFuelContainer, 0), Some(FUEL_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceResultContainer, 2), Some(OUTPUT_SLOT));
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceResultContainer, 1), None);
        assert_eq!(kind.slot_of(&ContainerEnumName::FurnaceIngredientContainer, 0), None);
        assert_eq!(FurnaceKind::Smoker.slot_of(&ContainerEnumName::SmokerIngredientContainer, 0), Some(INPUT_SLOT));
    }

    #[test]
    fn block_identifiers_map_to_kinds_and_lit_state() {
        let (_, blocks) = registries();
        let furnace = |identifier: &str| furnace_block(&blocks, blocks.get_block_id(identifier).unwrap());
        assert_eq!(furnace("minecraft:furnace"), Some((FurnaceKind::Furnace, false)));
        assert_eq!(furnace("minecraft:lit_smoker"), Some((FurnaceKind::Smoker, true)));
        assert_eq!(furnace("minecraft:lit_blast_furnace"), Some((FurnaceKind::BlastFurnace, true)));
        assert_eq!(furnace("minecraft:chest"), None);
    }

    fn registries() -> (ItemRegistry, BlockRegistry) {
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        (world.remove_resource::<ItemRegistry>().expect("item registry inserted"), blocks)
    }

    #[test]
    fn furnace_nbt_roundtrips_items_and_progress() {
        let (items, blocks) = registries();
        let coal = items.get("minecraft:coal").unwrap();
        let ore = items.get("minecraft:iron_ore").unwrap();
        let mut state = FurnaceState::new();
        state.slots.set(
            INPUT_SLOT,
            ItemStack {
                id: ore,
                count: 5,
                ..ItemStack::default()
            },
        );
        state.slots.set(
            FUEL_SLOT,
            ItemStack {
                id: coal,
                count: 3,
                ..ItemStack::default()
            },
        );
        state.burn_time = 900;
        state.burn_duration = 1600;
        state.cook_time = 42;
        state.stored_experience = 350;

        let nbt = furnace_to_nbt(BlockEntityComponent::movable("Smoker").base_tag(4, 70, -2), &state, &items, &blocks);
        let bytes = nbtx::to_le_bytes(&nbt).expect("serializes");
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).expect("deserializes");
        let restored = furnace_from_nbt(&decoded, &items, &|tag| resolve_block_tag(None, tag));

        assert_eq!(restored.slots.slots(), state.slots.slots());
        assert_eq!((restored.burn_time, restored.burn_duration, restored.cook_time), (900, 1600, 42));
        assert_eq!(restored.stored_experience, 350);
        let nbtx::Value::Compound(tag) = &decoded else { panic!("compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Smoker".into())));
        assert_eq!(tag.get("y".as_bytes()), Some(&nbtx::Value::Int(70)));
    }

    #[test]
    fn experience_rounds_down_and_up_by_the_fraction() {
        assert_eq!(round_experience(0.0, 0.0), 0);
        assert_eq!(round_experience(3.0, 0.0), 3);
        assert_eq!(round_experience(2.1, 0.95), 3);
        assert_eq!(round_experience(2.1, 0.85), 2);
        assert_eq!(round_experience(f32::NAN, 0.5), 0);
    }

    #[test]
    fn taking_the_output_pays_its_experience_and_the_stored_experience() {
        let (items, _) = registries();
        let recipes = RecipeRegistry::vanilla(&items);
        let diamond = items.get("minecraft:diamond").unwrap();
        let mut state = FurnaceState::new();
        state.stored_experience = 300;

        assert_eq!(state.experience_on_take(&recipes, INPUT_SLOT, &stack(diamond, 4)), 0);
        assert_eq!(state.stored_experience, 300);
        assert_eq!(state.experience_on_take(&recipes, OUTPUT_SLOT, &stack(diamond, 4)), 7);
        assert_eq!(state.stored_experience, 0);

        state.slots.set(OUTPUT_SLOT, stack(diamond, 2));
        state.stored_experience = 100;
        assert_eq!(state.experience_on_break(&recipes), 3);
    }

    #[test]
    fn legacy_stored_experience_loads_unscaled() {
        let (items, _) = registries();
        let mut tag = nbtx::Compound::new();
        tag.insert("StoredXP".into(), nbtx::Value::Short(12));
        assert_eq!(furnace_from_nbt(&nbtx::Value::Compound(tag), &items, &|tag| resolve_block_tag(None, tag)).stored_experience, 12);
    }

    #[test]
    fn lit_and_unlit_blocks_keep_their_facing() {
        let (_, blocks) = registries();
        let unlit = blocks.get_block_id("minecraft:furnace").unwrap();
        let lit = block_variant(&blocks, unlit, true).unwrap();
        assert_eq!(furnace_block(&blocks, lit), Some((FurnaceKind::Furnace, true)));
        assert_eq!(block_variant(&blocks, lit, false), Some(unlit));

        let east = blocks
            .get_block_id_with_states("minecraft:smoker", &[("minecraft:cardinal_direction", BlockState::Enum("east".into()))])
            .unwrap();
        let lit_east = block_variant(&blocks, east, true).unwrap();
        assert_ne!(lit_east, lit);
        assert_eq!(block_variant(&blocks, lit_east, false), Some(east));
    }

    #[test]
    fn taking_from_a_furnace_window_pays_the_experience_to_the_viewer_and_updates_the_block_entity() {
        use crate::inventory::window::{Window, WindowOf};
        use crate::level::DimensionId;
        use crate::world::block_entity::{BlockEntityBehaviors, BlockEntityKey};
        use bevy_ecs::message::Messages;
        use glam::IVec3;

        let (items, blocks) = registries();
        let recipes = RecipeRegistry::vanilla(&items);
        let at = IVec3::new(4, 10, 4);
        let mut level = crate::tests::flat_dimension(&blocks);
        let furnace = blocks.get_block_id("minecraft:furnace").unwrap();
        assert!(level.set_block(at.into(), 0, furnace));
        let ingot = ItemStack {
            id: items.get("minecraft:iron_ingot").unwrap(),
            count: 4,
            ..ItemStack::default()
        };
        let mut behaviors = BlockEntityBehaviors::default();
        behaviors.register("Furnace", Arc::new(FurnaceBehavior));

        let mut world = World::new();
        world.insert_resource(items);
        world.insert_resource(blocks);
        world.insert_resource(recipes);
        crate::tests::spawn_level(&mut world, level);
        world.insert_resource(behaviors);
        world.init_resource::<ActiveBlockEntities>();
        world.init_resource::<Messages<InventoryActivity>>();
        let viewer = world.spawn_empty().id();
        let key = BlockEntityKey::new(DimensionId(0), at);
        let window = world
            .spawn((
                Window {
                    kind: window_kind::FURNACE,
                    id: ContainerID(1),
                },
                WindowOf(viewer),
                BlockWindow(key),
            ))
            .id();
        let behavior = FurnaceWindow::new(FurnaceKind::Furnace);
        assert!(behavior.open(&mut world, window));
        world.resource_mut::<ActiveBlockEntities>().inventory_mut(&key).unwrap().set(OUTPUT_SLOT, ingot);

        let mut edited = behavior.inventory(&world, window).unwrap();
        edited.set(OUTPUT_SLOT, ItemStack::air());
        behavior.commit(&mut world, window, edited);

        assert!(world.resource::<ActiveBlockEntities>().inventory(&key).unwrap().get(OUTPUT_SLOT).is_none_or(ItemStack::is_empty));
        let earned: Vec<(Entity, i32)> = world
            .resource::<Messages<InventoryActivity>>()
            .iter_current_update_messages()
            .filter_map(|message| match message {
                InventoryActivity::ExperienceEarned { entity, amount } => Some((*entity, *amount)),
                _ => None,
            })
            .collect();
        assert_eq!(earned.len(), 1);
        assert_eq!(earned[0].0, viewer);
        assert!(earned[0].1 > 0);
    }
}
