use crate::item::item_stack::ItemStack;
use crate::player::potion::sync::vanilla_potions;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use std::collections::HashSet;

fn vanilla_recipes(items: &ItemRegistry) -> RecipeRegistry {
    let potions = vanilla_potions();
    let mut recipes = RecipeRegistry::vanilla(items);
    recipes.load_brewing(items, &|name| potions.meta_of(name));
    recipes
}

fn stack(items: &ItemRegistry, identifier: &str, meta: u32) -> ItemStack {
    ItemStack {
        id: items.get(identifier).unwrap_or_else(|| panic!("{identifier}")),
        count: 1,
        meta,
        ..ItemStack::default()
    }
}

#[test]
fn every_mix_in_the_file_loads_and_every_ingredient_is_accepted() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    assert_eq!(table.potion_mixes().len(), 70);
    assert_eq!(table.container_mixes().len(), 2);
    assert_eq!(table.potion_containers().len(), 3);
    for mix in table.potion_mixes() {
        assert!(table.is_ingredient(&ItemStack {
            id: mix.ingredient,
            count: 1,
            ..ItemStack::default()
        }));
    }
}

#[test]
fn no_pair_of_mixes_collides_and_every_target_is_a_known_potion() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let potions = vanilla_potions();
    let mut pairs = HashSet::new();
    for mix in table.potion_mixes() {
        assert!(pairs.insert((mix.from, mix.ingredient)));
        assert!(potions.get(mix.to).is_some());
    }
}

#[test]
fn water_and_nether_wart_make_an_awkward_potion() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let potions = vanilla_potions();
    let water = stack(&items, "minecraft:potion", 0);
    let wart = stack(&items, "minecraft:nether_wart", 0);

    let awkward = table.mix(&wart, &water).unwrap();
    assert_eq!(awkward.id, water.id);
    assert_eq!(awkward.meta, potions.meta_of("awkward").unwrap());
}

#[test]
fn awkward_potions_take_effect_potions_and_those_extend_and_amplify() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let potions = vanilla_potions();
    let meta = |name: &str| potions.meta_of(name).unwrap();
    let step = |ingredient: &str, from: &str| table.mix(&stack(&items, ingredient, 0), &stack(&items, "minecraft:potion", meta(from))).map(|result| result.meta);

    assert_eq!(step("minecraft:blaze_powder", "awkward"), Some(meta("strength")));
    assert_eq!(step("minecraft:redstone", "strength"), Some(meta("long_strength")));
    assert_eq!(step("minecraft:glowstone_dust", "strength"), Some(meta("strong_strength")));
    assert_eq!(step("minecraft:fermented_spider_eye", "swiftness"), Some(meta("slowness")));
    assert_eq!(step("minecraft:glowstone_dust", "water"), Some(meta("thick")));
}

#[test]
fn gunpowder_makes_a_splash_potion_that_keeps_its_effect_and_dragon_breath_a_lingering_one() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let strength = vanilla_potions().meta_of("strength").unwrap();

    let splash = table.mix(&stack(&items, "minecraft:gunpowder", 0), &stack(&items, "minecraft:potion", strength)).unwrap();
    assert_eq!(items.identifier(splash.id), Some("minecraft:splash_potion"));
    assert_eq!(splash.meta, strength);

    let lingering = table.mix(&stack(&items, "minecraft:dragon_breath", 0), &splash).unwrap();
    assert_eq!(items.identifier(lingering.id), Some("minecraft:lingering_potion"));
    assert_eq!(lingering.meta, strength);
}

#[test]
fn splash_potions_take_the_same_potion_mixes() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let potions = vanilla_potions();
    let splash_awkward = stack(&items, "minecraft:splash_potion", potions.meta_of("awkward").unwrap());

    let result = table.mix(&stack(&items, "minecraft:golden_carrot", 0), &splash_awkward).unwrap();
    assert_eq!(items.identifier(result.id), Some("minecraft:splash_potion"));
    assert_eq!(result.meta, potions.meta_of("night_vision").unwrap());
}

#[test]
fn unknown_pairs_and_empty_bottles_do_not_mix() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let awkward = vanilla_potions().meta_of("awkward").unwrap();

    assert!(table.mix(&stack(&items, "minecraft:stick", 0), &stack(&items, "minecraft:potion", 0)).is_none());
    assert!(table.mix(&stack(&items, "minecraft:nether_wart", 0), &stack(&items, "minecraft:glass_bottle", 0)).is_none());
    assert!(table.mix(&stack(&items, "minecraft:nether_wart", 0), &stack(&items, "minecraft:potion", awkward)).is_none());
    assert!(table.mix(&stack(&items, "minecraft:gunpowder", 0), &stack(&items, "minecraft:splash_potion", 0)).is_none());
    assert!(table.mix(&ItemStack::air(), &stack(&items, "minecraft:potion", 0)).is_none());
}

#[test]
fn blaze_powder_is_the_only_fuel_and_gives_twenty_brews() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();

    assert_eq!(table.fuel_uses(&stack(&items, "minecraft:blaze_powder", 0)), Some(20));
    assert_eq!(table.fuel_uses(&stack(&items, "minecraft:coal", 0)), None);
    assert_eq!(table.fuel_uses(&ItemStack::air()), None);
}

#[test]
fn ingredients_and_bottles_are_told_apart() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();

    assert!(table.is_ingredient(&stack(&items, "minecraft:nether_wart", 0)));
    assert!(table.is_ingredient(&stack(&items, "minecraft:dragon_breath", 0)));
    assert!(!table.is_ingredient(&stack(&items, "minecraft:stick", 0)));
    assert!(!table.is_ingredient(&ItemStack::air()));
    for bottle in ["minecraft:glass_bottle", "minecraft:potion", "minecraft:splash_potion", "minecraft:lingering_potion"] {
        assert!(table.is_bottle(&stack(&items, bottle, 0)), "{bottle}");
    }
    assert!(!table.is_bottle(&stack(&items, "minecraft:bucket", 0)));
}

#[test]
fn the_crafting_packet_carries_every_mix_with_network_ids() {
    let items = ItemRegistry::vanilla();
    let recipes = vanilla_recipes(&items);
    let table = recipes.brewing();
    let packet = recipes.to_crafting_packet(&items);
    let id = |name: &str| i32::from(items.get(name).unwrap());

    assert_eq!(packet.potion_mixes.len(), table.potion_mixes().len() * table.potion_containers().len());
    for container in table.potion_containers() {
        for mix in table.potion_mixes() {
            let found = packet.potion_mixes.iter().any(|entry| {
                entry.input_potion_id == i32::from(*container)
                    && entry.input_item_aux == mix.from as i32
                    && entry.reagent_item_id == i32::from(mix.ingredient)
                    && entry.reagent_item_aux == 0
                    && entry.output_potion_id == i32::from(*container)
                    && entry.output_item_aux == mix.to as i32
            });
            assert!(found);
        }
    }

    let potions = vanilla_potions();
    let strength = potions.meta_of("strength").unwrap() as i32;
    let awkward = potions.meta_of("awkward").unwrap() as i32;
    assert!(packet.potion_mixes.iter().any(|entry| {
        (entry.input_potion_id, entry.input_item_aux, entry.reagent_item_id, entry.output_potion_id, entry.output_item_aux)
            == (id("minecraft:splash_potion"), awkward, id("minecraft:blaze_powder"), id("minecraft:splash_potion"), strength)
    }));

    let containers: Vec<(i32, i32, i32)> = packet.container_mixes.iter().map(|entry| (entry.input_item_id, entry.reagent_item_id, entry.output_item_id)).collect();
    assert_eq!(
        containers,
        vec![
            (id("minecraft:potion"), id("minecraft:gunpowder"), id("minecraft:splash_potion")),
            (id("minecraft:splash_potion"), id("minecraft:dragon_breath"), id("minecraft:lingering_potion")),
        ]
    );
}

mod stand {
    use super::super::state::{BREW_TICKS, BREWING_SLOTS, Brewing, BrewingStep, FIRST_BOTTLE_SLOT, FUEL_SLOT, INGREDIENT_SLOT, block_variant, bottles_present, load_stand_slots};
    use super::super::window::{BrewingWindow, slot_of};
    use super::{stack, vanilla_recipes};
    use crate::block::component::brewing_stand_component::BrewingStandComponent;
    use crate::inventory::Inventory;
    use crate::inventory::block_window::BlockWindow;
    use crate::inventory::container::Container;
    use crate::inventory::window::{Window, WindowBehavior, WindowOf};
    use crate::item::item_stack::ItemStack;
    use crate::level::Dimension;
    use crate::level::DimensionId;
    use crate::level::block_entity::{BlockEntityPlugin, block_entity_at, stored_nbt, track_block_entity_chunks};
    use crate::player::potion::sync::vanilla_potions;
    use crate::protocol::BedrockProtocol;
    use crate::registry::block_registry::BlockRegistry;
    use crate::registry::item_registry::ItemRegistry;
    use crate::registry::recipe_registry::RecipeRegistry;
    use crate::world::block_entity::BlockEntityKey;
    use bedrock::protocol::v662::enums::ContainerID;
    use bedrock::protocol::v2259::enums::ContainerEnumName;
    use bevy_app::App;
    use bevy_ecs::prelude::{Entity, World};
    use chorus_vanilla_data::window_kind;
    use glam::IVec3;
    use std::ops::{Deref, DerefMut};

    const AT: IVec3 = IVec3::new(4, 10, 4);

    #[derive(Clone)]
    struct Stand {
        slots: Inventory,
        brewing: Brewing,
    }

    impl Deref for Stand {
        type Target = Brewing;

        fn deref(&self) -> &Brewing {
            &self.brewing
        }
    }

    impl DerefMut for Stand {
        fn deref_mut(&mut self) -> &mut Brewing {
            &mut self.brewing
        }
    }

    impl Stand {
        fn advance(&mut self, recipes: &RecipeRegistry) -> BrewingStep {
            self.brewing.advance(&mut self.slots, recipes.brewing())
        }

        fn can_brew(&self, recipes: &RecipeRegistry) -> bool {
            self.brewing.can_brew(&self.slots, recipes.brewing())
        }

        fn wants_tick(&self, recipes: &RecipeRegistry) -> bool {
            self.brewing.wants_tick(&self.slots, recipes.brewing())
        }
    }

    struct Fixture {
        items: ItemRegistry,
        blocks: BlockRegistry,
        recipes: RecipeRegistry,
        meta: Box<dyn Fn(&str) -> u32>,
    }

    impl Fixture {
        fn new() -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let potions = vanilla_potions();
            let items = ItemRegistry::vanilla();
            Self {
                recipes: vanilla_recipes(&items),
                items,
                blocks,
                meta: Box::new(move |name| potions.meta_of(name).unwrap()),
            }
        }

        fn state(&self) -> Stand {
            Stand {
                slots: Inventory::new(BREWING_SLOTS),
                brewing: Brewing::default(),
            }
        }

        fn item(&self, identifier: &str, meta: u32) -> ItemStack {
            stack(&self.items, identifier, meta)
        }

        fn potion(&self, name: &str) -> ItemStack {
            self.item("minecraft:potion", (self.meta)(name))
        }

        fn stocked(&self, ingredient: &str, bottles: [ItemStack; 3], fuel: ItemStack) -> Stand {
            let mut state = self.state();
            state.slots.set(INGREDIENT_SLOT, self.item(ingredient, 0));
            for (index, bottle) in bottles.into_iter().enumerate() {
                state.slots.set(FIRST_BOTTLE_SLOT + index, bottle);
            }
            state.slots.set(FUEL_SLOT, fuel);
            state
        }

        fn run(&self, state: &mut Stand, ticks: usize) {
            for _ in 0..ticks {
                state.advance(&self.recipes);
            }
        }

        fn blaze(&self, count: u16) -> ItemStack {
            ItemStack {
                count,
                ..self.item("minecraft:blaze_powder", 0)
            }
        }
    }

    fn held(state: &Stand, slot: usize) -> ItemStack {
        state.slots.get(slot).cloned().unwrap_or_else(ItemStack::air)
    }

    fn stand_world(edit: impl FnOnce(&mut nbtx::Compound)) -> (World, Entity) {
        let fixture = Fixture::new();
        let mut level: Dimension = crate::tests::flat_dimension(&fixture.blocks);
        let stand = fixture.blocks.get_block_id("minecraft:brewing_stand").unwrap();
        assert!(level.set_block(AT.into(), 0, stand));
        let mut tag = fixture
            .blocks
            .component::<crate::block::component::block_entity_component::BlockEntityComponent>(stand)
            .unwrap()
            .base_tag(AT.x, AT.y, AT.z);
        edit(&mut tag);
        crate::tests::store_block_entity(&mut level, AT, tag);

        let mut app = App::new();
        app.add_plugins((
            BlockEntityPlugin::<BrewingStandComponent, Brewing>::new(Brewing::load, Brewing::save),
            BlockEntityPlugin::<BrewingStandComponent, Container>::new(load_stand_slots, Container::save),
        ));
        let mut world = std::mem::take(app.world_mut());
        crate::tests::spawn_level(&mut world, level);
        world.insert_resource(fixture.items);
        world.insert_resource(fixture.blocks);
        world.insert_resource(fixture.recipes);
        track_block_entity_chunks(&mut world);
        let entity = block_entity_at(&world, DimensionId(0), AT).expect("the stand has a block entity");
        (world, entity)
    }

    #[test]
    fn a_stand_loads_a_blaze_powder_as_twenty_uses_even_with_nothing_to_brew() {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        state.slots.set(FUEL_SLOT, fixture.blaze(3));

        fixture.run(&mut state, 1);

        assert_eq!((state.fuel_amount, state.fuel_total), (20, 20));
        assert_eq!(held(&state, FUEL_SLOT).count, 2);
        assert_eq!(state.brew_time, 0);
    }

    #[test]
    fn items_that_are_not_fuel_are_never_consumed_as_fuel() {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        state.slots.set(FUEL_SLOT, fixture.item("minecraft:coal", 0));

        fixture.run(&mut state, 5);

        assert_eq!(state.fuel_amount, 0);
        assert_eq!(held(&state, FUEL_SLOT).count, 1);
    }

    #[test]
    fn water_bottles_become_awkward_potions_after_the_brew_time() {
        let fixture = Fixture::new();
        let water = fixture.potion("water");
        let mut state = fixture.stocked("minecraft:nether_wart", [water.clone(), water.clone(), ItemStack::air()], fixture.blaze(1));
        state.slots.set(
            INGREDIENT_SLOT,
            ItemStack {
                count: 2,
                ..fixture.item("minecraft:nether_wart", 0)
            },
        );

        fixture.run(&mut state, 1);
        assert_eq!(state.brew_time, BREW_TICKS);
        fixture.run(&mut state, usize::from(BREW_TICKS.unsigned_abs()) - 1);
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT), water);
        assert_eq!(state.brew_time, 1);

        let step = state.advance(&fixture.recipes);

        assert!(step.brewed);
        assert!(step.items);
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT), fixture.potion("awkward"));
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT + 1), fixture.potion("awkward"));
        assert!(held(&state, FIRST_BOTTLE_SLOT + 2).is_empty());
        assert_eq!(held(&state, INGREDIENT_SLOT).count, 1);
        assert_eq!(state.fuel_amount, 19);
        assert_eq!(state.brew_time, 0);
    }

    #[test]
    fn a_stack_of_ingredients_keeps_brewing_with_the_remaining_fuel() {
        let fixture = Fixture::new();
        let mut state = fixture.stocked("minecraft:nether_wart", [fixture.potion("water"), ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        state.slots.set(
            INGREDIENT_SLOT,
            ItemStack {
                count: 2,
                ..fixture.item("minecraft:nether_wart", 0)
            },
        );

        fixture.run(&mut state, 401);
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT), fixture.potion("awkward"));
        assert!(!state.can_brew(&fixture.recipes));
        assert!(!state.wants_tick(&fixture.recipes));

        state.slots.set(FIRST_BOTTLE_SLOT, fixture.potion("water"));
        assert!(state.wants_tick(&fixture.recipes));
        fixture.run(&mut state, 402);
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT), fixture.potion("awkward"));
        assert!(held(&state, INGREDIENT_SLOT).is_empty());
        assert_eq!(state.fuel_amount, 18);
    }

    #[test]
    fn gunpowder_turns_every_potion_in_the_stand_into_a_splash_potion() {
        let fixture = Fixture::new();
        let strength = fixture.potion("strength");
        let mut state = fixture.stocked("minecraft:gunpowder", [strength.clone(), fixture.potion("awkward"), strength], fixture.blaze(1));

        fixture.run(&mut state, 402);

        for slot in FIRST_BOTTLE_SLOT..FIRST_BOTTLE_SLOT + 3 {
            assert_eq!(fixture.items.identifier(held(&state, slot).id), Some("minecraft:splash_potion"));
        }
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT).meta, (fixture.meta)("strength"));
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT + 1).meta, (fixture.meta)("awkward"));
    }

    #[test]
    fn a_bottle_that_does_not_mix_stays_while_the_others_change() {
        let fixture = Fixture::new();
        let mut state = fixture.stocked(
            "minecraft:nether_wart",
            [fixture.potion("water"), fixture.potion("strength"), fixture.item("minecraft:glass_bottle", 0)],
            fixture.blaze(1),
        );

        fixture.run(&mut state, 402);

        assert_eq!(held(&state, FIRST_BOTTLE_SLOT), fixture.potion("awkward"));
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT + 1), fixture.potion("strength"));
        assert_eq!(held(&state, FIRST_BOTTLE_SLOT + 2), fixture.item("minecraft:glass_bottle", 0));
    }

    #[test]
    fn nothing_brews_without_fuel_or_a_valid_recipe() {
        let fixture = Fixture::new();
        let water = fixture.potion("water");

        let mut no_fuel = fixture.stocked("minecraft:nether_wart", [water.clone(), ItemStack::air(), ItemStack::air()], ItemStack::air());
        fixture.run(&mut no_fuel, 500);
        assert_eq!(no_fuel.brew_time, 0);
        assert_eq!(held(&no_fuel, FIRST_BOTTLE_SLOT), water);
        assert!(!no_fuel.wants_tick(&fixture.recipes));

        let mut no_recipe = fixture.stocked("minecraft:stick", [water.clone(), ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        fixture.run(&mut no_recipe, 500);
        assert_eq!(no_recipe.brew_time, 0);
        assert_eq!(held(&no_recipe, FIRST_BOTTLE_SLOT), water);
        assert_eq!(no_recipe.fuel_amount, 20);

        let mut no_bottles = fixture.stocked("minecraft:nether_wart", [ItemStack::air(), ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        fixture.run(&mut no_bottles, 500);
        assert_eq!(no_bottles.brew_time, 0);
        assert_eq!(held(&no_bottles, INGREDIENT_SLOT).count, 1);
    }

    #[test]
    fn swapping_the_ingredient_or_removing_the_bottles_cancels_the_brew() {
        let fixture = Fixture::new();
        let water = fixture.potion("water");
        let mut swapped = fixture.stocked("minecraft:nether_wart", [water.clone(), ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        fixture.run(&mut swapped, 100);
        assert!(swapped.brew_time > 0);
        swapped.slots.set(INGREDIENT_SLOT, fixture.item("minecraft:sugar", 0));
        fixture.run(&mut swapped, 1);
        assert_eq!(swapped.brew_time, 0);
        assert_eq!(held(&swapped, FIRST_BOTTLE_SLOT), water);

        let mut emptied = fixture.stocked("minecraft:nether_wart", [water, ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        fixture.run(&mut emptied, 100);
        emptied.slots.set(FIRST_BOTTLE_SLOT, ItemStack::air());
        fixture.run(&mut emptied, 1);
        assert_eq!(emptied.brew_time, 0);
        assert_eq!(emptied.fuel_amount, 20);
    }

    #[test]
    fn the_client_sees_the_brew_time_and_the_fuel() {
        let (mut world, stand) = stand_world(|_| {});
        let viewer = world.spawn_empty().id();
        let window = world
            .spawn((
                Window {
                    kind: window_kind::BREWING_STAND,
                    id: ContainerID(3),
                },
                WindowOf(viewer),
                BlockWindow(BlockEntityKey::new(DimensionId(0), AT)),
            ))
            .id();
        let behavior = BrewingWindow;
        assert!(behavior.open(&mut world, window));
        {
            let mut brewing = world.get_mut::<Brewing>(stand).unwrap();
            brewing.brew_time = 250;
            brewing.fuel_amount = 7;
            brewing.fuel_total = 20;
        }

        let values: Vec<(i32, i32)> = behavior
            .data_packets(&world, window)
            .into_iter()
            .map(|packet| match packet {
                BedrockProtocol::ContainerSetDataPacket(data) => (data.id, data.value),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(values, vec![(0, 250), (1, 7), (2, 20)]);
    }

    #[test]
    fn a_brew_finishes_once_and_the_block_follows_the_bottles() {
        let fixture = Fixture::new();
        let block_id = fixture.blocks.get_block_id("minecraft:brewing_stand").unwrap();
        let mut state = fixture.stocked("minecraft:nether_wart", [fixture.potion("water"), ItemStack::air(), fixture.potion("water")], fixture.blaze(1));
        assert_eq!(
            block_variant(&fixture.blocks, block_id, bottles_present(&state.slots)),
            Some(block_variant(&fixture.blocks, block_id, [true, false, true]).unwrap())
        );

        let brewed = (0..402).filter(|_| state.advance(&fixture.recipes).brewed).count();
        assert_eq!(brewed, 1);
    }

    #[test]
    fn container_names_map_onto_stand_slots() {
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandInputContainer, 0), Some(INGREDIENT_SLOT));
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandResultContainer, 0), None);
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandResultContainer, 1), Some(FIRST_BOTTLE_SLOT));
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandResultContainer, 3), Some(FIRST_BOTTLE_SLOT + 2));
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandResultContainer, 4), None);
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandFuelContainer, 0), Some(FUEL_SLOT));
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandFuelContainer, 4), Some(FUEL_SLOT));
        assert_eq!(slot_of(&ContainerEnumName::BrewingStandInputContainer, 1), None);
        assert_eq!(slot_of(&ContainerEnumName::FurnaceFuelContainer, 0), None);
    }

    #[test]
    fn each_slot_takes_only_its_own_kind_of_item() {
        let fixture = Fixture::new();
        let window = BrewingWindow;
        let recipes = vanilla_recipes(&fixture.items);
        let accepts = |slot: usize, stack: &ItemStack| window.accepts(&fixture.items, &recipes, slot, stack);

        assert!(accepts(INGREDIENT_SLOT, &fixture.item("minecraft:nether_wart", 0)));
        assert!(!accepts(INGREDIENT_SLOT, &fixture.item("minecraft:stick", 0)));
        assert!(accepts(FIRST_BOTTLE_SLOT, &fixture.item("minecraft:glass_bottle", 0)));
        assert!(accepts(FIRST_BOTTLE_SLOT + 2, &fixture.potion("water")));
        assert!(accepts(FIRST_BOTTLE_SLOT, &fixture.item("minecraft:lingering_potion", 0)));
        assert!(!accepts(
            FIRST_BOTTLE_SLOT,
            &ItemStack {
                count: 2,
                ..fixture.item("minecraft:glass_bottle", 0)
            }
        ));
        assert!(!accepts(FIRST_BOTTLE_SLOT, &fixture.item("minecraft:nether_wart", 0)));
        assert!(accepts(FUEL_SLOT, &fixture.blaze(5)));
        assert!(!accepts(FUEL_SLOT, &fixture.item("minecraft:coal", 0)));
    }

    #[test]
    fn the_block_shows_which_bottle_slots_are_filled() {
        let fixture = Fixture::new();
        let empty = fixture.blocks.get_block_id("minecraft:brewing_stand").unwrap();

        let first_and_third = block_variant(&fixture.blocks, empty, [true, false, true]).unwrap();
        assert_ne!(first_and_third, empty);
        assert_eq!(block_variant(&fixture.blocks, first_and_third, [true, false, true]), Some(first_and_third));
        assert_eq!(block_variant(&fixture.blocks, first_and_third, [false, false, false]), Some(empty));

        let mut state = fixture.state();
        state.slots.set(FIRST_BOTTLE_SLOT + 1, fixture.potion("water"));
        assert_eq!(bottles_present(&state.slots), [false, true, false]);
        let second = block_variant(&fixture.blocks, empty, bottles_present(&state.slots)).unwrap();
        assert_ne!(second, first_and_third);
    }

    #[test]
    fn a_saved_stand_keeps_its_items_and_progress() {
        let fixture = Fixture::new();
        let water = fixture.potion("water");
        let (mut world, stand) = stand_world(|_| {});
        world.get_mut::<Container>(stand).unwrap().slots.set(FIRST_BOTTLE_SLOT, water.clone());
        {
            let mut brewing = world.get_mut::<Brewing>(stand).unwrap();
            brewing.brew_time = 123;
            brewing.fuel_amount = 11;
            brewing.fuel_total = 20;
        }

        let saved = stored_nbt(&mut world, stand).expect("the stand saves");
        assert_eq!(saved.get("id".as_bytes()), Some(&nbtx::Value::String("BrewingStand".into())));
        assert_eq!(saved.get("CookTime".as_bytes()), Some(&nbtx::Value::Short(123)));
        assert_eq!(saved.get("FuelAmount".as_bytes()), Some(&nbtx::Value::Short(11)));
        assert_eq!(saved.get("FuelTotal".as_bytes()), Some(&nbtx::Value::Short(20)));

        let (reloaded, again) = stand_world(|tag| *tag = saved);
        assert_eq!(reloaded.get::<Container>(again).unwrap().slots.get(FIRST_BOTTLE_SLOT), Some(&water));
        let brewing = reloaded.get::<Brewing>(again).unwrap();
        assert_eq!((brewing.brew_time, brewing.fuel_amount, brewing.fuel_total), (123, 11, 20));
    }

    #[test]
    fn missing_nbt_gives_an_empty_idle_stand() {
        let fixture = Fixture::new();
        let (world, stand) = stand_world(|_| {});
        let slots = &world.get::<Container>(stand).unwrap().slots;
        assert!(slots.slots().iter().all(ItemStack::is_empty));
        assert!(!world.get::<Brewing>(stand).unwrap().wants_tick(slots, fixture.recipes.brewing()));
    }

    #[test]
    fn a_saved_stand_is_woken_when_it_is_brewing_or_has_work_waiting() {
        let fixture = Fixture::new();
        let mut brewing = fixture.stocked("minecraft:nether_wart", [fixture.potion("water"), ItemStack::air(), ItemStack::air()], fixture.blaze(1));
        let waiting = brewing.clone();
        brewing.brew_time = 200;
        brewing.fuel_amount = 5;
        assert!(brewing.wants_tick(&fixture.recipes));
        assert!(waiting.wants_tick(&fixture.recipes));
        assert!(!fixture.state().wants_tick(&fixture.recipes));
    }
}
