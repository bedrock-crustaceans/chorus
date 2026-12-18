use crate::actor::orb::spawn_orbs;
use crate::block::BlockId;
use crate::block::component::block_component::BlockComponent;
use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::window_component::WindowKind;
use crate::block::state::block_state::BlockState;
use crate::inventory::Inventory;
use crate::inventory::InventoryActivity;
use crate::inventory::block_window::{self, WindowContainers};
use crate::inventory::container::{Container, StoredExperience};
use crate::inventory::window::{Window, WindowBehavior, WindowBehaviors, WindowOf};
use crate::item::item_stack::ItemStack;
use crate::item::smelting::SmeltingTable;
use crate::level::Dimension;
use crate::level::block_entity::{BlockEntity, BlockEntityOf, BlockEntityPlugin, BlockEntityTickPlugin, Destroyed, Stored};
use crate::level::block_tick::TickCtx;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::Players;
use crate::server::ServerState;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::ContainerSetDataPacket;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Component, Entity, Insert, IntoScheduleConfigs, Query, Res, ResMut, With, World};
use chorus_vanilla_data::{DEFINITIONS, window_kind};
use std::sync::Arc;

pub const FURNACE_SLOTS: usize = 3;
pub const INPUT_SLOT: usize = 0;
pub const FUEL_SLOT: usize = 1;
pub const OUTPUT_SLOT: usize = 2;

const BURN_TIME: &str = "BurnTime";
const BURN_DURATION: &str = "BurnDuration";
const COOK_TIME: &str = "CookTime";

const DATA_COOK_TIME: i32 = 0;
const DATA_BURN_TIME: i32 = 1;
const DATA_BURN_DURATION: i32 = 2;

pub fn furnace_component(window: &WindowKind) -> Option<&'static FurnaceComponent> {
    DEFINITIONS
        .iter()
        .flat_map(|definition| definition.components.iter())
        .filter_map(|component| {
            let component: &dyn BlockComponent = &**component;
            component.as_any().downcast_ref::<FurnaceComponent>()
        })
        .find(|furnace| furnace.window == *window)
}

pub fn furnace_block(blocks: &BlockRegistry, block_id: BlockId) -> Option<(FurnaceComponent, bool)> {
    let component = blocks.component::<FurnaceComponent>(block_id)?;
    Some((component.clone(), component.lit))
}

fn block_variant(blocks: &BlockRegistry, block_id: BlockId, lit: bool) -> Option<BlockId> {
    let identifier = blocks.component::<FurnaceComponent>(block_id)?.identifier(lit);
    let permutation = blocks.get_permutation(block_id)?;
    let states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (&**name, value.clone())).collect();

    blocks.get_block_id_with_states(identifier, &states)
}

pub fn accepts(furnace: &FurnaceComponent, table: &SmeltingTable, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        INPUT_SLOT => table.recipe(stack.id).is_some_and(|recipe| furnace.smelts_group(recipe.group.name())),
        FUEL_SLOT => table.fuel(stack.id).is_some(),
        _ => false,
    }
}

fn stack(slots: &Inventory, slot: usize) -> ItemStack {
    slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
}

fn has_room_for(slots: &Inventory, output: &ItemStack, max_stack: &dyn Fn(i16) -> u16) -> bool {
    let held = stack(slots, OUTPUT_SLOT);
    held.is_empty() || (held.is_same(output) && held.count + output.count <= max_stack(held.id))
}

fn finish(slots: &mut Inventory, output: &ItemStack) {
    let input = stack(slots, INPUT_SLOT);
    slots.set(
        INPUT_SLOT,
        ItemStack {
            count: input.count.saturating_sub(1),
            ..input
        },
    );
    let held = stack(slots, OUTPUT_SLOT);
    let produced = if held.is_empty() {
        output.clone()
    } else {
        ItemStack {
            count: held.count + output.count,
            ..held
        }
    };
    slots.set(OUTPUT_SLOT, produced);
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Smelting {
    pub burn_time: i16,
    pub burn_duration: i16,
    pub cook_time: i16,
    cook_item: i16,
}

fn short_of(stored: &Stored, key: &str) -> i16 {
    match stored.get(key) {
        Some(nbtx::Value::Short(value)) => (*value).max(0),
        _ => 0,
    }
}

impl Smelting {
    pub fn load(_: &FurnaceComponent, stored: &Stored) -> Option<Self> {
        let burn_time = short_of(stored, BURN_TIME);
        Some(Self {
            burn_time,
            burn_duration: short_of(stored, BURN_DURATION).max(burn_time),
            cook_time: short_of(stored, COOK_TIME),
            cook_item: 0,
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(BURN_TIME.into(), nbtx::Value::Short(self.burn_time));
        tag.insert(BURN_DURATION.into(), nbtx::Value::Short(self.burn_duration));
        tag.insert(COOK_TIME.into(), nbtx::Value::Short(self.cook_time));
    }

    pub fn is_lit(&self) -> bool {
        self.burn_time > 0
    }

    fn ignite(&mut self, slots: &mut Inventory, table: &SmeltingTable) -> bool {
        let fuel_stack = stack(slots, FUEL_SLOT);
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
        slots.set(FUEL_SLOT, left);
        true
    }

    pub fn can_ignite(slots: &Inventory, furnace: &FurnaceComponent, table: &SmeltingTable, max_stack: &dyn Fn(i16) -> u16) -> bool {
        let input = stack(slots, INPUT_SLOT);
        let fuel = stack(slots, FUEL_SLOT);
        let smeltable = (!input.is_empty())
            .then(|| table.recipe(input.id))
            .flatten()
            .is_some_and(|recipe| furnace.smelts_group(recipe.group.name()) && has_room_for(slots, &recipe.output, max_stack));
        smeltable && !fuel.is_empty() && table.fuel(fuel.id).is_some()
    }

    pub fn advance(&mut self, slots: &mut Inventory, furnace: &FurnaceComponent, table: &SmeltingTable, max_stack: &dyn Fn(i16) -> u16) -> bool {
        let mut items = false;
        self.burn_time = (self.burn_time - 1).max(0);
        let input = stack(slots, INPUT_SLOT);
        let recipe = (!input.is_empty()).then(|| table.recipe(input.id)).flatten().filter(|recipe| furnace.smelts_group(recipe.group.name()));
        match recipe {
            Some(recipe) if has_room_for(slots, &recipe.output, max_stack) => {
                if self.cook_item != 0 && self.cook_item != input.id {
                    self.cook_time = 0;
                }
                self.cook_item = input.id;
                if self.burn_time == 0 {
                    items |= self.ignite(slots, table);
                }
                if self.is_lit() {
                    self.cook_time += 1;
                    if self.cook_time >= furnace.cook_ticks {
                        self.cook_time = 0;
                        finish(slots, &recipe.output);
                        items = true;
                    }
                } else {
                    self.cook_time = (self.cook_time - 2).max(0);
                }
            }
            Some(_) if !self.is_lit() => self.cook_time = (self.cook_time - 2).max(0),
            Some(_) => {}
            None => {
                self.cook_time = 0;
                self.cook_item = 0;
            }
        }
        if !self.is_lit() {
            self.burn_duration = 0;
        }
        items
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

fn smelted_experience(recipes: &RecipeRegistry, stack: &ItemStack) -> i32 {
    round_experience(recipes.smelting().experience(stack.id) * f32::from(stack.count), rand::random())
}

fn withdraw_stored_experience(stored: &mut StoredExperience) -> i32 {
    round_experience(std::mem::take(&mut stored.0) as f32 / STORED_EXPERIENCE_SCALE, rand::random())
}

pub fn experience_on_take(stored: &mut StoredExperience, recipes: &RecipeRegistry, slot: usize, taken: &ItemStack) -> i32 {
    if slot != OUTPUT_SLOT {
        return 0;
    }
    smelted_experience(recipes, taken) + withdraw_stored_experience(stored)
}

pub fn experience_on_break(slots: &Inventory, stored: &mut StoredExperience, recipes: &RecipeRegistry) -> i32 {
    let output = stack(slots, OUTPUT_SLOT);
    let smelted = if output.is_empty() { 0 } else { smelted_experience(recipes, &output) };
    smelted + withdraw_stored_experience(stored)
}

pub fn smelt(tick: &mut TickCtx, furnace: Entity, smelting: &Smelting, (recipes, items): (Res<RecipeRegistry>, Res<ItemRegistry>)) {
    let Some((furnace_data, lit)) = furnace_block(tick.registry(), tick.id()) else { return };
    let Some(container) = tick.get::<Container>(furnace) else { return };
    let mut slots = container.slots.clone();
    let mut next = *smelting;
    let max_stack = |id| items.max_stack_size(id);
    let changed_items = next.advance(&mut slots, &furnace_data, recipes.smelting(), &max_stack);
    if changed_items && let Some(container) = tick.get_mut::<Container>(furnace) {
        container.slots = slots.clone();
    }
    if next != *smelting
        && let Some(smelting) = tick.get_mut::<Smelting>(furnace)
    {
        *smelting = next;
    }
    if next.is_lit() != lit
        && let Some(variant) = block_variant(tick.registry(), tick.id(), next.is_lit())
    {
        let pos = tick.pos();
        tick.set(pos, 0, variant);
    }
    if !next.is_lit() && next.cook_time == 0 && !Smelting::can_ignite(&slots, &furnace_data, recipes.smelting(), &max_stack) {
        tick.idle(furnace);
    }
}

pub fn drop_furnace_experience(
    destroyed: On<Insert<Destroyed>>,
    mut furnaces: Query<(&Container, &mut StoredExperience, &BlockEntity, &BlockEntityOf), With<Smelting>>,
    dimensions: Query<&Dimension>,
    recipes: Res<RecipeRegistry>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Ok((container, mut stored, at, of)) = furnaces.get_mut(destroyed.entity) else { return };
    let Ok(dimension) = dimensions.get(of.0) else { return };
    let amount = experience_on_break(&container.slots, &mut stored, &recipes);
    spawn_orbs(&mut commands, &mut server_state, amount, at.pos.as_vec3(), dimension.id());
}

fn slot_packet(window: ContainerID, container: ContainerEnumName, inventory: &Inventory, slot: usize) -> BedrockProtocol {
    let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
    BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName { container, dynamic_id: None }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot))),
        }
        .into(),
    )
}

pub struct FurnaceWindow {
    furnace: FurnaceComponent,
    container_type: ContainerType,
    ingredient_container: ContainerEnumName,
}

impl FurnaceWindow {
    pub const fn new(furnace: FurnaceComponent, container_type: ContainerType, ingredient_container: ContainerEnumName) -> Self {
        Self {
            furnace,
            container_type,
            ingredient_container,
        }
    }

    fn slot_container(&self, slot: usize) -> Option<ContainerEnumName> {
        match slot {
            INPUT_SLOT => Some(self.ingredient_container.clone()),
            FUEL_SLOT => Some(ContainerEnumName::FurnaceFuelContainer),
            OUTPUT_SLOT => Some(ContainerEnumName::FurnaceResultContainer),
            _ => None,
        }
    }

    fn index_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        let index = (INPUT_SLOT..FURNACE_SLOTS).find(|index| self.slot_container(*index).is_some_and(|known| std::mem::discriminant(&known) == std::mem::discriminant(container)))?;

        (slot == 0 || slot == index).then_some(index)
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
    let (Some(containers), Some(before)) = (world.get::<WindowContainers>(window).cloned(), block_window::container_inventory(world, window)) else {
        return 0;
    };
    let taken: Vec<(usize, ItemStack)> = taken_from(&before, edited).collect();
    let Some(mut stored) = world.get::<StoredExperience>(containers.lead).copied() else {
        return 0;
    };
    let recipes = world.resource::<RecipeRegistry>();
    let amount = taken.iter().map(|(slot, stack)| experience_on_take(&mut stored, recipes, *slot, stack)).sum();
    if let Some(mut current) = world.get_mut::<StoredExperience>(containers.lead) {
        current.set_if_neq(stored);
    }
    amount
}

impl WindowBehavior for FurnaceWindow {
    fn container_type(&self) -> ContainerType {
        self.container_type.clone()
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        self.index_of(container, slot)
    }

    fn accepts(&self, _items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        accepts(&self.furnace, recipes.smelting(), slot, stack)
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (INPUT_SLOT..FURNACE_SLOTS)
            .filter_map(|slot| self.slot_container(slot).map(|container| slot_packet(window, container, inventory, slot)))
            .collect()
    }

    fn data_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        let (Some(open), Some(containers)) = (world.get::<Window>(window), world.get::<WindowContainers>(window)) else {
            return Vec::new();
        };
        let Some(furnace) = world.get::<Smelting>(containers.lead) else {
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
        block_window::open_block_container(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::block_container_is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::container_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        let experience = take_experience(world, window, &edited);
        let viewer = world.get::<WindowOf>(window).map(|viewer| viewer.0);
        block_window::commit_containers(world, window, edited);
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
        app.add_plugins((
            BlockEntityPlugin::<FurnaceComponent, Smelting>::new(Smelting::load, Smelting::save),
            BlockEntityTickPlugin::<Smelting>::new(smelt),
        ))
        .add_observer(drop_furnace_experience)
        .add_systems(Players, block_window::refresh_progress::<Smelting>.after(block_window::refresh_container_windows));
        let mut windows = app.world_mut().resource_mut::<WindowBehaviors>();
        for (window, container_type, ingredient) in [
            (window_kind::FURNACE, ContainerType::Furnace, ContainerEnumName::FurnaceIngredientContainer),
            (window_kind::BLAST_FURNACE, ContainerType::BlastFurnace, ContainerEnumName::BlastFurnaceIngredientContainer),
            (window_kind::SMOKER, ContainerType::Smoker, ContainerEnumName::SmokerIngredientContainer),
        ] {
            if let Some(furnace) = furnace_component(&window) {
                windows.register(window, Arc::new(FurnaceWindow::new(furnace.clone(), container_type, ingredient)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::inventory_component::InventoryComponent;
    use crate::inventory::block_window::BlockWindow;
    use crate::inventory::window::{Window, WindowOf};
    use crate::item::smelting::{Fuel, SmeltGroup, SmeltingRecipe};
    use crate::level::DimensionId;
    use crate::level::block_entity::{block_entity_at, stored_nbt, track_block_entity_chunks};
    use crate::world::block_entity::BlockEntityKey;
    use bevy_ecs::message::Messages;
    use glam::IVec3;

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
    const AT: IVec3 = IVec3::new(4, 10, 4);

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

    struct Loaded {
        slots: Inventory,
        smelting: Smelting,
    }

    impl Loaded {
        fn stack(&self, slot: usize) -> ItemStack {
            super::stack(&self.slots, slot)
        }

        fn is_lit(&self) -> bool {
            self.smelting.is_lit()
        }
    }

    fn loaded(input: ItemStack, fuel: ItemStack) -> Loaded {
        let mut slots = Inventory::new(FURNACE_SLOTS);
        slots.set(INPUT_SLOT, input);
        slots.set(FUEL_SLOT, fuel);
        Loaded { slots, smelting: Smelting::default() }
    }

    fn component(window: WindowKind) -> FurnaceComponent {
        furnace_component(&window).unwrap().clone()
    }

    fn furnace() -> FurnaceComponent {
        component(window_kind::FURNACE)
    }

    fn blast_furnace() -> FurnaceComponent {
        component(window_kind::BLAST_FURNACE)
    }

    fn smoker() -> FurnaceComponent {
        component(window_kind::SMOKER)
    }

    fn window_of(window: WindowKind, container_type: ContainerType, ingredient: ContainerEnumName) -> FurnaceWindow {
        FurnaceWindow::new(component(window), container_type, ingredient)
    }

    fn run(state: &mut Loaded, kind: FurnaceComponent, ticks: usize) {
        let table = table();
        for _ in 0..ticks {
            state.smelting.advance(&mut state.slots, &kind, &table, &|_| 64);
        }
    }

    fn count(state: &Loaded, slot: usize) -> u16 {
        state.stack(slot).count
    }

    #[test]
    fn an_unlit_furnace_can_ignite_only_with_matching_input_fuel_and_room() {
        let table = table();
        let can_ignite = |state: &Loaded, kind: FurnaceComponent| Smelting::can_ignite(&state.slots, &kind, &table, &|_| 64);

        assert!(can_ignite(&loaded(stack(IRON_ORE, 1), stack(COAL, 1)), furnace()));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), stack(COAL, 1)), smoker()));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), ItemStack::default()), furnace()));
        assert!(!can_ignite(&loaded(stack(IRON_ORE, 1), stack(IRON_ORE, 1)), furnace()));

        let mut full = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        full.slots.set(OUTPUT_SLOT, stack(GLASS, 1));
        assert!(!can_ignite(&full, furnace()));
    }

    #[test]
    fn a_furnace_smelts_an_item_in_two_hundred_ticks() {
        let mut state = loaded(stack(IRON_ORE, 2), stack(COAL, 1));

        run(&mut state, furnace(), 199);
        assert_eq!(count(&state, OUTPUT_SLOT), 0);
        assert!(state.is_lit());
        assert_eq!(count(&state, FUEL_SLOT), 0);

        run(&mut state, furnace(), 1);
        assert_eq!(state.stack(OUTPUT_SLOT), stack(IRON, 1));
        assert_eq!(count(&state, INPUT_SLOT), 1);
        assert_eq!(state.smelting.cook_time, 0);
    }

    #[test]
    fn blast_furnaces_and_smokers_cook_twice_as_fast_but_only_their_group() {
        let mut blast = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut blast, blast_furnace(), 100);
        assert_eq!(count(&blast, OUTPUT_SLOT), 1);

        let mut refused = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut refused, blast_furnace(), 300);
        assert_eq!(count(&refused, OUTPUT_SLOT), 0);
        assert!(!refused.is_lit());
        assert_eq!(count(&refused, FUEL_SLOT), 1);

        let mut smoked = loaded(stack(BEEF, 1), stack(COAL, 1));
        run(&mut smoked, smoker(), 100);
        assert_eq!(smoked.stack(OUTPUT_SLOT), stack(STEAK, 1));

        let mut sand = loaded(stack(SAND, 1), stack(COAL, 1));
        run(&mut sand, smoker(), 300);
        assert_eq!(count(&sand, OUTPUT_SLOT), 0);
    }

    #[test]
    fn fuel_burns_for_its_duration_and_the_next_piece_is_taken_when_it_runs_out() {
        let mut state = loaded(stack(IRON_ORE, 5), stack(STICK, 2));

        run(&mut state, furnace(), 1);
        assert_eq!((state.smelting.burn_time, state.smelting.burn_duration), (100, 100));
        assert_eq!(count(&state, FUEL_SLOT), 1);

        run(&mut state, furnace(), 100);
        assert_eq!(count(&state, FUEL_SLOT), 0);
        assert_eq!(state.smelting.burn_duration, 100);
        assert!(state.is_lit());

        run(&mut state, furnace(), 120);
        assert!(!state.is_lit());
        assert_eq!(state.smelting.burn_duration, 0);
        assert_eq!(count(&state, OUTPUT_SLOT), 1);
    }

    #[test]
    fn a_furnace_without_fuel_or_input_does_nothing() {
        let mut no_fuel = loaded(stack(IRON_ORE, 1), ItemStack::air());
        run(&mut no_fuel, furnace(), 50);
        assert_eq!((no_fuel.smelting.burn_time, no_fuel.smelting.cook_time), (0, 0));

        let mut no_input = loaded(ItemStack::air(), stack(COAL, 1));
        run(&mut no_input, furnace(), 50);
        assert_eq!(count(&no_input, FUEL_SLOT), 1);

        let mut not_fuel = loaded(stack(IRON_ORE, 1), stack(IRON, 4));
        run(&mut not_fuel, furnace(), 50);
        assert!(!not_fuel.is_lit());
    }

    #[test]
    fn a_full_or_different_output_stops_smelting() {
        let mut full = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        full.slots.set(OUTPUT_SLOT, stack(IRON, 64));
        run(&mut full, furnace(), 300);
        assert_eq!(count(&full, INPUT_SLOT), 1);
        assert_eq!(count(&full, FUEL_SLOT), 1);

        let mut other = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        other.slots.set(OUTPUT_SLOT, stack(GLASS, 1));
        run(&mut other, furnace(), 300);
        assert_eq!(count(&other, INPUT_SLOT), 1);

        let mut stacking = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        stacking.slots.set(OUTPUT_SLOT, stack(IRON, 10));
        run(&mut stacking, furnace(), 200);
        assert_eq!(count(&stacking, OUTPUT_SLOT), 11);
    }

    #[test]
    fn changing_the_input_resets_the_progress() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(COAL, 1));
        run(&mut state, furnace(), 150);
        assert_eq!(state.smelting.cook_time, 150);

        state.slots.set(INPUT_SLOT, stack(SAND, 1));
        run(&mut state, furnace(), 1);
        assert_eq!(state.smelting.cook_time, 1);

        state.slots.set(INPUT_SLOT, ItemStack::air());
        run(&mut state, furnace(), 1);
        assert_eq!(state.smelting.cook_time, 0);
    }

    #[test]
    fn progress_cools_down_when_the_fire_is_out() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(STICK, 1));
        run(&mut state, furnace(), 101);
        assert_eq!(state.smelting.cook_time, 98);
        assert!(!state.is_lit());

        run(&mut state, furnace(), 10);
        assert_eq!(state.smelting.cook_time, 78);
    }

    #[test]
    fn burning_a_container_fuel_leaves_the_container_behind() {
        let mut state = loaded(stack(IRON_ORE, 1), stack(LAVA, 1));
        run(&mut state, furnace(), 1);

        assert_eq!(state.stack(FUEL_SLOT), stack(BUCKET, 1));
        assert!(state.is_lit());
    }

    #[test]
    fn only_smeltable_inputs_and_fuels_are_accepted() {
        let table = table();
        assert!(accepts(&furnace(), &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(!accepts(&blast_furnace(), &table, INPUT_SLOT, &stack(SAND, 1)));
        assert!(accepts(&smoker(), &table, INPUT_SLOT, &stack(BEEF, 1)));
        assert!(!accepts(&furnace(), &table, INPUT_SLOT, &stack(COAL, 1)));
        assert!(accepts(&furnace(), &table, FUEL_SLOT, &stack(COAL, 1)));
        assert!(!accepts(&furnace(), &table, FUEL_SLOT, &stack(SAND, 1)));
        assert!(!accepts(&furnace(), &table, OUTPUT_SLOT, &stack(GLASS, 1)));
    }

    #[test]
    fn container_names_map_onto_furnace_slots() {
        let kind = window_of(window_kind::BLAST_FURNACE, ContainerType::BlastFurnace, ContainerEnumName::BlastFurnaceIngredientContainer);
        assert_eq!(kind.index_of(&ContainerEnumName::BlastFurnaceIngredientContainer, 0), Some(INPUT_SLOT));
        assert_eq!(kind.index_of(&ContainerEnumName::FurnaceFuelContainer, 1), Some(FUEL_SLOT));
        assert_eq!(kind.index_of(&ContainerEnumName::FurnaceFuelContainer, 0), Some(FUEL_SLOT));
        assert_eq!(kind.index_of(&ContainerEnumName::FurnaceResultContainer, 2), Some(OUTPUT_SLOT));
        assert_eq!(kind.index_of(&ContainerEnumName::FurnaceResultContainer, 1), None);
        assert_eq!(kind.index_of(&ContainerEnumName::FurnaceIngredientContainer, 0), None);
        assert_eq!(
            window_of(window_kind::SMOKER, ContainerType::Smoker, ContainerEnumName::SmokerIngredientContainer).index_of(&ContainerEnumName::SmokerIngredientContainer, 0),
            Some(INPUT_SLOT)
        );
    }

    #[test]
    fn block_identifiers_map_to_kinds_and_lit_state() {
        let (_, blocks) = registries();
        let lookup = |identifier: &str| furnace_block(&blocks, blocks.get_block_id(identifier).unwrap()).map(|(furnace, lit)| (furnace.window, lit));
        assert_eq!(lookup("minecraft:furnace"), Some((window_kind::FURNACE, false)));
        assert_eq!(lookup("minecraft:lit_smoker"), Some((window_kind::SMOKER, true)));
        assert_eq!(lookup("minecraft:lit_blast_furnace"), Some((window_kind::BLAST_FURNACE, true)));
        assert_eq!(lookup("minecraft:chest"), None);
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

    fn furnace_world(edit: impl FnOnce(&mut nbtx::Compound)) -> (World, Entity) {
        let (items, blocks) = registries();
        let recipes = RecipeRegistry::vanilla(&items);
        let mut level = crate::tests::flat_dimension(&blocks);
        let furnace = blocks.get_block_id("minecraft:furnace").unwrap();
        assert!(level.set_block(AT.into(), 0, furnace));
        let mut tag = blocks
            .component::<crate::block::component::block_entity_component::BlockEntityComponent>(furnace)
            .unwrap()
            .base_tag(AT.x, AT.y, AT.z);
        edit(&mut tag);
        crate::tests::store_block_entity(&mut level, AT, tag);

        let mut app = App::new();
        app.add_plugins((
            BlockEntityPlugin::<InventoryComponent, Container>::new(Container::load, Container::save),
            BlockEntityPlugin::<FurnaceComponent, StoredExperience>::new(StoredExperience::load, StoredExperience::save),
            BlockEntityPlugin::<FurnaceComponent, Smelting>::new(Smelting::load, Smelting::save),
        ));
        let mut world = std::mem::take(app.world_mut());
        crate::tests::spawn_level(&mut world, level);
        world.insert_resource(items);
        world.insert_resource(blocks);
        world.insert_resource(recipes);
        track_block_entity_chunks(&mut world);
        let entity = block_entity_at(&world, DimensionId(0), AT).expect("the furnace has a block entity");
        (world, entity)
    }

    #[test]
    fn a_saved_furnace_keeps_its_items_progress_and_experience() {
        let (items, _) = registries();
        let ore = stack(items.get("minecraft:iron_ore").unwrap(), 5);
        let (mut world, furnace) = furnace_world(|_| {});
        world.get_mut::<Container>(furnace).unwrap().slots.set(INPUT_SLOT, ore.clone());
        *world.get_mut::<Smelting>(furnace).unwrap() = Smelting {
            burn_time: 900,
            burn_duration: 1600,
            cook_time: 42,
            cook_item: ore.id,
        };
        world.get_mut::<StoredExperience>(furnace).unwrap().0 = 350;

        let saved = stored_nbt(&mut world, furnace).expect("the furnace saves");
        assert_eq!(saved.get("id".as_bytes()), Some(&nbtx::Value::String("Furnace".into())));
        let (reloaded, again) = furnace_world(|tag| *tag = saved);
        assert_eq!(
            reloaded.get::<Container>(again).unwrap().slots.get(INPUT_SLOT).map(|stack| (stack.id, stack.count)),
            Some((ore.id, ore.count))
        );
        let smelting = reloaded.get::<Smelting>(again).unwrap();
        assert_eq!((smelting.burn_time, smelting.burn_duration, smelting.cook_time), (900, 1600, 42));
        assert_eq!(reloaded.get::<StoredExperience>(again), Some(&StoredExperience(350)));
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
        let mut stored = StoredExperience(300);

        assert_eq!(experience_on_take(&mut stored, &recipes, INPUT_SLOT, &stack(diamond, 4)), 0);
        assert_eq!(stored.0, 300);
        assert_eq!(experience_on_take(&mut stored, &recipes, OUTPUT_SLOT, &stack(diamond, 4)), 7);
        assert_eq!(stored.0, 0);

        let mut slots = Inventory::new(FURNACE_SLOTS);
        slots.set(OUTPUT_SLOT, stack(diamond, 2));
        let mut stored = StoredExperience(100);
        assert_eq!(experience_on_break(&slots, &mut stored, &recipes), 3);
    }

    #[test]
    fn legacy_stored_experience_loads_unscaled() {
        let (world, furnace) = furnace_world(|tag| {
            tag.insert("StoredXP".into(), nbtx::Value::Short(12));
        });
        assert_eq!(world.get::<StoredExperience>(furnace), Some(&StoredExperience(12)));
    }

    #[test]
    fn lit_and_unlit_blocks_keep_their_facing() {
        let (_, blocks) = registries();
        let unlit = blocks.get_block_id("minecraft:furnace").unwrap();
        let lit = block_variant(&blocks, unlit, true).unwrap();
        assert_eq!(furnace_block(&blocks, lit).map(|(furnace, lit)| (furnace.window, lit)), Some((window_kind::FURNACE, true)));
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
        let (mut world, furnace) = furnace_world(|_| {});
        world.init_resource::<Messages<InventoryActivity>>();
        world.init_resource::<Messages<crate::inventory::container::BlockContainerChanged>>();
        let ingot = stack(world.resource::<ItemRegistry>().get("minecraft:iron_ingot").unwrap(), 4);
        let viewer = world.spawn_empty().id();
        let window = world
            .spawn((
                Window {
                    kind: window_kind::FURNACE,
                    id: ContainerID(1),
                },
                WindowOf(viewer),
                BlockWindow(BlockEntityKey::new(DimensionId(0), AT)),
            ))
            .id();
        let behavior = window_of(window_kind::FURNACE, ContainerType::Furnace, ContainerEnumName::FurnaceIngredientContainer);
        assert!(behavior.open(&mut world, window));
        world.get_mut::<Container>(furnace).unwrap().slots.set(OUTPUT_SLOT, ingot);

        let mut edited = behavior.inventory(&world, window).unwrap();
        edited.set(OUTPUT_SLOT, ItemStack::air());
        behavior.commit(&mut world, window, edited);

        assert!(world.get::<Container>(furnace).unwrap().slots.get(OUTPUT_SLOT).is_none_or(ItemStack::is_empty));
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
