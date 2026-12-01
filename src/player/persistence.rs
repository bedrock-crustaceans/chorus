use crate::entity::components::transform::Transform;
use crate::item::item_data::ItemData;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::Level;
use crate::level::player_data::{PlayerData, StoredItem, StoredSlot, StoredSpawn, StoredVitals};
use crate::level::storage::LevelStorage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::effect::Effects;
use crate::player::experience::Experience;
use crate::player::gamemode::Gamemode;
use crate::player::health::{Dead, Health};
use crate::player::hunger::Hunger;
use crate::player::identity::PlayerIdentity;
use crate::player::spawn::{SpawnPoint, respawn_target};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::inventory::{EnderChest, Inventory, MAIN_SIZE, PlayerInventory};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Has, Query, Res, World};
use glam::{Vec2, Vec3};
use tracing::{error, warn};

pub struct JoinState {
    pub position: Vec3,
    pub rotation: Vec2,
    pub dimension: i32,
    pub gamemode: Gamemode,
    pub inventory: PlayerInventory,
    pub ender_chest: EnderChest,
    pub health: Health,
    pub hunger: Hunger,
    pub spawn: Option<SpawnPoint>,
    pub effects: Effects,
    pub experience: Experience,
}

impl JoinState {
    pub fn for_player(identity: &PlayerIdentity, level: &Level, items: &ItemRegistry, default_gamemode: Gamemode) -> Self {
        stored_data(level, identity).map_or_else(|| Self::fresh(level, default_gamemode), |data| Self::restore(&data, items, level))
    }

    fn world_spawn(level: &Level) -> Vec3 {
        level.spawn.as_vec3() + Vec3::new(0.5, PLAYER_EYE_HEIGHT, 0.5)
    }

    fn fresh(level: &Level, default_gamemode: Gamemode) -> Self {
        Self {
            position: Self::world_spawn(level),
            rotation: Vec2::ZERO,
            dimension: 0,
            gamemode: default_gamemode,
            inventory: PlayerInventory::new(),
            ender_chest: EnderChest::new(),
            health: Health::default(),
            hunger: Hunger::default(),
            spawn: None,
            effects: Effects::default(),
            experience: Experience::default(),
        }
    }

    fn restore(data: &PlayerData, items: &ItemRegistry, level: &Level) -> Self {
        let mut inventory = PlayerInventory::new();
        restore_main(&data.inventory, &mut inventory, items, level);
        restore_slots(&data.armor, inventory.armor_mut(), items, level);
        restore_slots(&data.offhand, inventory.offhand_mut(), items, level);
        inventory.set_held_slot(data.selected_slot);
        let mut ender_chest = EnderChest::new();
        restore_slots(&data.ender_chest, &mut ender_chest.0, items, level);
        let (position, dimension) = match data.position {
            Some(position) if level.has_dimension(data.dimension) => (position, data.dimension),
            _ => (Self::world_spawn(level), 0),
        };
        Self {
            position,
            rotation: data.rotation,
            dimension,
            gamemode: Gamemode::from_id(data.gamemode).unwrap_or_default(),
            inventory,
            ender_chest,
            health: data.vitals.health.map_or_else(Health::default, Health::with_current),
            hunger: Hunger::restored(data.vitals.food, data.vitals.saturation, data.vitals.exhaustion),
            spawn: data.spawn.map(SpawnPoint::from),
            effects: Effects::restore(&data.effects),
            experience: Experience::restored(&data.experience),
        }
    }
}

fn stored_data(level: &Level, identity: &PlayerIdentity) -> Option<PlayerData> {
    match level.storage()?.load_player(&identity.uuid().to_string()) {
        Ok(data) => data,
        Err(err) => {
            error!("failed to load the data of {}: {err}", identity.name());
            None
        }
    }
}

pub(crate) fn restore_slots(slots: &[StoredSlot], inventory: &mut Inventory, items: &ItemRegistry, level: &Level) {
    for StoredSlot { slot, item } in slots {
        if let Some(stack) = item_stack(item, items, level) {
            inventory.set(*slot as usize, stack);
        }
    }
}

pub fn item_stack(item: &StoredItem, items: &ItemRegistry, level: &Level) -> Option<ItemStack> {
    let Some(id) = items.get(&item.name) else {
        warn!("dropping {} x {}: the item is not registered", item.count, item.name);
        return None;
    };
    let block_runtime_id = match item.block.as_ref() {
        Some(block) => level.resolve_block_tag(block).unwrap_or_else(|| {
            warn!("the block state of a stored {} could not be resolved, using air", item.name);
            0
        }),
        None => 0,
    };
    let data = item.tag.as_ref().map(ItemData::from_tag);
    Some(
        ItemStack {
            id,
            count: item.count as u16,
            meta: item.damage.max(0) as u32,
            block_runtime_id,
            data: None,
        }
        .with_data(data),
    )
}

pub fn stored_item(stack: &ItemStack, items: &ItemRegistry, blocks: &BlockRegistry) -> Option<StoredItem> {
    if stack.is_empty() {
        return None;
    }
    let block = match blocks.get_permutation(stack.block_runtime_id).map(|permutation| permutation.to_nbt()) {
        Some(nbtx::Value::Compound(block)) if stack.block_runtime_id != 0 => Some(block),
        _ => None,
    };
    Some(StoredItem {
        name: items.identifier(stack.id)?.to_owned(),
        count: stack.count.min(i8::MAX as u16) as u8,
        damage: stack.meta as i16,
        block,
        tag: stack.data.as_ref().map(|data| data.to_tag()),
    })
}

pub(crate) fn stored_slots(inventory: &Inventory, items: &ItemRegistry, blocks: &BlockRegistry) -> Vec<StoredSlot> {
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| {
            Some(StoredSlot {
                slot: slot as u8,
                item: stored_item(stack, items, blocks)?,
            })
        })
        .collect()
}

type Snapshotted<'a> = (
    &'a Transform,
    &'a DimensionId,
    &'a Gamemode,
    &'a PlayerInventory,
    Option<&'a EnderChest>,
    &'a Health,
    &'a Hunger,
    &'a Effects,
    &'a Experience,
    Option<&'a SpawnPoint>,
);

type Persisted = (
    &'static PlayerIdentity,
    Has<Dead>,
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    Option<&'static EnderChest>,
    &'static Health,
    &'static Hunger,
    &'static Effects,
    &'static Experience,
    Option<&'static SpawnPoint>,
);

fn main_with_pending(inventory: &PlayerInventory, items: &ItemRegistry) -> (Inventory, Vec<ItemStack>) {
    let mut main = inventory.main().clone();
    let mut overflow = Vec::new();
    let pending = inventory.craft().slots().iter().chain(inventory.cursor().slots()).filter(|stack| !stack.is_empty());
    for stack in pending {
        if !main.add(stack.clone(), items.max_stack_size(stack.id)) {
            overflow.push(stack.clone());
        }
    }
    (main, overflow)
}

fn stored_main(inventory: &PlayerInventory, items: &ItemRegistry, blocks: &BlockRegistry) -> Vec<StoredSlot> {
    let (main, overflow) = main_with_pending(inventory, items);
    let mut slots = stored_slots(&main, items, blocks);
    let overflow_slots = overflow.iter().enumerate().filter_map(|(index, stack)| {
        Some(StoredSlot {
            slot: (MAIN_SIZE + index) as u8,
            item: stored_item(stack, items, blocks)?,
        })
    });
    slots.extend(overflow_slots);
    slots
}

fn restore_main(slots: &[StoredSlot], inventory: &mut PlayerInventory, items: &ItemRegistry, level: &Level) {
    let (main, overflow): (Vec<StoredSlot>, Vec<StoredSlot>) = slots.iter().cloned().partition(|stored| (stored.slot as usize) < MAIN_SIZE);
    restore_slots(&main, inventory.main_mut(), items, level);
    let spilled: Vec<ItemStack> = overflow.iter().filter_map(|stored| item_stack(&stored.item, items, level)).collect();
    for stack in spilled {
        let max = items.max_stack_size(stack.id);
        if !inventory.main_mut().add(stack.clone(), max) {
            let free = inventory.craft().slots().iter().position(|slot| slot.is_empty());
            let target = match free {
                Some(index) => (inventory.craft_mut(), index),
                None => (inventory.cursor_mut(), 0),
            };
            target.0.set(target.1, stack);
        }
    }
}

struct Context<'a> {
    items: &'a ItemRegistry,
    blocks: &'a BlockRegistry,
    level: &'a Level,
}

fn snapshot(dead: bool, (transform, dimension, gamemode, inventory, ender_chest, health, hunger, effects, experience, spawn): Snapshotted, context: &Context) -> PlayerData {
    let Context { items, blocks, level } = *context;
    let respawned = Hunger::default();
    let hunger = if dead { &respawned } else { hunger };
    let (position, dimension) = if dead {
        let target = respawn_target(spawn, level, blocks);
        (target.feet + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0), target.dimension)
    } else {
        (transform.position, dimension.0)
    };
    PlayerData {
        position: Some(position),
        rotation: transform.rotation,
        dimension,
        gamemode: gamemode.id(),
        selected_slot: inventory.held_slot(),
        inventory: stored_main(inventory, items, blocks),
        armor: stored_slots(inventory.armor(), items, blocks),
        offhand: stored_slots(inventory.offhand(), items, blocks),
        ender_chest: ender_chest.map(|chest| stored_slots(&chest.0, items, blocks)).unwrap_or_default(),
        vitals: StoredVitals {
            health: Some(if dead { health.max() } else { health.current() }),
            food: Some(hunger.food),
            saturation: Some(hunger.saturation),
            exhaustion: Some(hunger.exhaustion),
        },
        spawn: spawn.copied().map(StoredSpawn::from),
        effects: effects.to_stored(),
        experience: experience.to_stored(),
    }
}

fn store(storage: &LevelStorage, identity: &PlayerIdentity, data: &PlayerData) {
    if let Err(err) = storage.save_player(&identity.uuid().to_string(), data) {
        error!("failed to save the data of {}: {err}", identity.name());
    }
}

pub fn save_players(world: &mut World) {
    let Some(storage) = world.get_resource::<Level>().and_then(|level| level.storage().cloned()) else {
        return;
    };
    let mut players = world.query::<Persisted>();
    let (Some(items), Some(blocks)) = (world.get_resource::<ItemRegistry>(), world.get_resource::<BlockRegistry>()) else {
        return;
    };
    let Some(level) = world.get_resource::<Level>() else { return };
    let context = Context { items, blocks, level };
    for (identity, dead, transform, dimension, gamemode, inventory, ender_chest, health, hunger, effects, experience, spawn) in players.iter(world) {
        store(
            &storage,
            identity,
            &snapshot(dead, (transform, dimension, gamemode, inventory, ender_chest, health, hunger, effects, experience, spawn), &context),
        );
    }
    storage.schedule_flush();
}

pub fn save_quitting_players(mut quits: MessageReader<PlayerConnectionMessage>, players: Query<Persisted>, level: Res<Level>, items: Res<ItemRegistry>, blocks: Res<BlockRegistry>) {
    let Some(storage) = level.storage() else { return };
    let context = Context {
        items: &items,
        blocks: &blocks,
        level: &level,
    };
    let mut saved = false;
    for message in quits.read() {
        let PlayerConnectionMessage::Quit { entity, .. } = message else { continue };
        if let Ok((identity, dead, transform, dimension, gamemode, inventory, ender_chest, health, hunger, effects, experience, spawn)) = players.get(*entity) {
            store(
                storage,
                identity,
                &snapshot(dead, (transform, dimension, gamemode, inventory, ender_chest, health, hunger, effects, experience, spawn), &context),
            );
            saved = true;
        }
    }
    if saved {
        storage.schedule_flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::level::generator::r#impl::void::VoidGenerator;
    use crate::level::player_data::StoredEffect;
    use crate::player::Player;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn cursor_and_crafting_grid_items_are_saved_in_the_main_inventory() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        let items = world.resource::<ItemRegistry>();
        let stack = |name: &str, count: u16| ItemStack {
            id: items.get(name).unwrap(),
            count,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        };
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, stack("minecraft:apple", 60));
        inventory.craft_mut().set(1, stack("minecraft:apple", 10));
        inventory.craft_mut().set(4, stack("minecraft:stick", 3));
        inventory.cursor_mut().set(0, stack("minecraft:coal", 5));

        let (main, overflow) = main_with_pending(&inventory, items);
        assert!(overflow.is_empty());

        let total = |name: &str| {
            main.slots()
                .iter()
                .filter(|slot| slot.id == items.get(name).unwrap() && !slot.is_empty())
                .map(|slot| slot.count)
                .sum::<u16>()
        };
        assert_eq!(total("minecraft:apple"), 70);
        assert_eq!(total("minecraft:stick"), 3);
        assert_eq!(total("minecraft:coal"), 5);
        assert_eq!(inventory.main().slots().iter().filter(|slot| !slot.is_empty()).count(), 1);
    }

    #[test]
    fn players_round_trip_through_storage() {
        let directory = std::env::temp_dir().join(format!("chorus_player_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let mut level = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let air_id = world.resource::<BlockRegistry>().air();
        level.insert_dimension(
            DimensionType::Overworld,
            VoidGenerator {
                biome: 1,
                air_id,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let storage = level.storage().cloned().expect("storage opens");
        world.insert_resource(level);

        let identity = PlayerIdentity::new("Steve".into(), String::new(), None);
        let stone = world.resource::<BlockRegistry>().get_block_id("minecraft:stone").unwrap();
        let stone_stack = ItemStack {
            id: world.resource::<ItemRegistry>().get("minecraft:stone").unwrap(),
            count: 12,
            meta: 0,
            block_runtime_id: stone,
            data: None,
        };
        let apple_stack = ItemStack {
            id: world.resource::<ItemRegistry>().get("minecraft:apple").unwrap(),
            count: 3,
            meta: 0,
            block_runtime_id: 0,
            data: Some(Box::new(ItemData {
                damage: 9,
                enchantments: vec![(17, 3)],
                ..ItemData::default()
            })),
        };
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(2, stone_stack.clone());
        inventory.main_mut().set(20, apple_stack.clone());
        inventory.offhand_mut().set(0, apple_stack.clone());
        inventory.armor_mut().set(1, apple_stack.clone());
        inventory.set_held_slot(2);
        let transform = Transform {
            position: Vec3::new(10.5, 80.62, -4.5),
            rotation: Vec2::new(12.0, 90.0),
            ..Transform::default()
        };
        let hunger = Hunger::restored(Some(9.0), Some(2.5), Some(1.25));
        let mut experience = Experience::default();
        experience.add_points(500);
        let spawn = SpawnPoint {
            dimension: 0,
            position: glam::IVec3::new(7, 65, -9),
            forced: true,
        };
        world.spawn((
            Player,
            identity.clone(),
            transform,
            DimensionId(0),
            Gamemode::Creative,
            inventory,
            Health::with_current(7.5),
            hunger,
            spawn,
            Effects::restore(&[StoredEffect {
                id: 10,
                amplifier: 1,
                duration: 400,
                show_particles: false,
                ambient: true,
            }]),
            experience,
        ));

        assert!(storage.load_player(&identity.uuid().to_string()).unwrap().is_none());
        save_players(&mut world);
        storage.flush_blocking().unwrap();

        let level = world.resource::<Level>();
        let joined = JoinState::for_player(&identity, level, world.resource::<ItemRegistry>(), Gamemode::Survival);
        assert_eq!(joined.position, transform.position);
        assert_eq!(joined.rotation, transform.rotation);
        assert_eq!(joined.gamemode, Gamemode::Creative);
        assert_eq!(joined.inventory.held_slot(), 2);
        assert_eq!(joined.inventory.main().get(2), Some(&stone_stack));
        assert_eq!(joined.inventory.main().get(20), Some(&apple_stack));
        assert_eq!(joined.inventory.offhand().get(0), Some(&apple_stack));
        assert_eq!(joined.inventory.armor().get(1), Some(&apple_stack));
        assert!(joined.inventory.main().get(0).unwrap().is_empty());
        assert_eq!(joined.health.current(), 7.5);
        assert_eq!(joined.spawn, Some(spawn));
        assert_eq!(
            (joined.experience.level(), joined.experience.points_in_level(), joined.experience.total()),
            (experience.level(), experience.points_in_level(), 500)
        );
        assert_eq!(
            joined.effects.to_stored(),
            vec![StoredEffect {
                id: 10,
                amplifier: 1,
                duration: 400,
                show_particles: false,
                ambient: true,
            }]
        );
        assert_eq!((joined.hunger.food, joined.hunger.saturation, joined.hunger.exhaustion), (9.0, 2.5, 1.25));

        let other = PlayerIdentity::new("Alex".into(), String::new(), None);
        let fresh = JoinState::for_player(&other, level, world.resource::<ItemRegistry>(), Gamemode::Adventure);
        assert_eq!(fresh.gamemode, Gamemode::Adventure);
        assert_eq!(fresh.spawn, None);
        let returning = JoinState::for_player(&identity, level, world.resource::<ItemRegistry>(), Gamemode::Adventure);
        assert_eq!(returning.gamemode, Gamemode::Creative);
        assert_eq!((fresh.health, fresh.hunger.food), (Health::default(), 20.0));
        assert!(fresh.inventory.main().slots().iter().all(ItemStack::is_empty));
        assert!(fresh.effects.is_empty());
        assert_eq!(fresh.experience, Experience::default());

        let player = world.query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<Player>>().single(&world).unwrap();
        world.entity_mut(player).insert(crate::player::health::Dead);
        save_players(&mut world);
        storage.flush_blocking().unwrap();
        let level = world.resource::<Level>();
        let respawning = JoinState::for_player(&identity, level, world.resource::<ItemRegistry>(), Gamemode::Survival);
        assert_eq!(respawning.health.current(), respawning.health.max());
        assert_eq!((respawning.hunger.food, respawning.hunger.saturation, respawning.hunger.exhaustion), (20.0, 5.0, 0.0));

        let uuid = identity.uuid().to_string();
        let mut stored = storage.load_player(&uuid).unwrap().unwrap();
        stored.dimension = 1;
        storage.save_player(&uuid, &stored).unwrap();
        let displaced = JoinState::for_player(&identity, level, world.resource::<ItemRegistry>(), Gamemode::Survival);
        assert_eq!(displaced.dimension, 0);
        assert_eq!(displaced.position, level.spawn.as_vec3() + Vec3::new(0.5, PLAYER_EYE_HEIGHT, 0.5));
        assert_eq!(displaced.inventory.main().get(2), Some(&stone_stack));
        assert_eq!(displaced.gamemode, Gamemode::Creative);

        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn stored_item_blocks_go_through_the_block_state_upgrader() {
        let directory = std::env::temp_dir().join(format!("chorus_item_upgrader_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let level = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);

        let mut block = nbtx::Compound::new();
        block.insert("name".into(), nbtx::Value::String("minecraft:wool".into()));
        let mut states = nbtx::Compound::new();
        states.insert("color".into(), nbtx::Value::String("silver".into()));
        block.insert("states".into(), nbtx::Value::Compound(states));
        block.insert("version".into(), nbtx::Value::Int((1 << 24) | (19 << 16) | (60 << 8)));
        let item = StoredItem {
            name: "minecraft:stone".to_owned(),
            count: 1,
            damage: 0,
            block: Some(block),
            tag: None,
        };
        let stack = item_stack(&item, world.resource::<ItemRegistry>(), &level).unwrap();
        assert_eq!(Some(stack.block_runtime_id), world.resource::<BlockRegistry>().get_block_id("minecraft:light_gray_wool"));

        drop(level);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn unknown_items_and_bad_slots_are_skipped() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        let items = world.resource::<ItemRegistry>();
        let stored = |name: &str, slot: u8| StoredSlot {
            slot,
            item: StoredItem {
                name: name.to_string(),
                count: 1,
                damage: 0,
                block: None,
                tag: None,
            },
        };
        let mut inventory = Inventory::new(4);
        restore_slots(
            &[stored("minecraft:nonexistent_item", 0), stored("minecraft:apple", 99), stored("minecraft:apple", 1)],
            &mut inventory,
            items,
            &Level::in_memory("test", 0),
        );
        assert!(inventory.get(0).unwrap().is_empty());
        assert!(!inventory.get(1).unwrap().is_empty());
    }

    #[test]
    fn pending_items_that_do_not_fit_survive_a_save_and_restore() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let items = world.resource::<ItemRegistry>();
        let blocks = world.resource::<BlockRegistry>();
        let level = Level::in_memory("overflow_test", 0);
        let stack = |name: &str, count: u16| ItemStack {
            id: items.get(name).unwrap(),
            count,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        };
        let mut inventory = PlayerInventory::new();
        for slot in 0..MAIN_SIZE {
            inventory.main_mut().set(slot, stack("minecraft:diamond", 64));
        }
        inventory.cursor_mut().set(0, stack("minecraft:coal", 5));

        let stored = stored_main(&inventory, items, blocks);
        let mut restored = PlayerInventory::new();
        restore_main(&stored, &mut restored, items, &level);

        let coal = items.get("minecraft:coal").unwrap();
        let held: u16 = restored
            .craft()
            .slots()
            .iter()
            .chain(restored.cursor().slots())
            .filter(|slot| slot.id == coal && !slot.is_empty())
            .map(|slot| slot.count)
            .sum();
        assert_eq!(held, 5);
    }

    #[test]
    fn a_dead_player_is_saved_at_the_respawn_point_with_full_health() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let items = world.resource::<ItemRegistry>();
        let blocks = world.resource::<BlockRegistry>();
        let level = Level::in_memory("dead_snapshot_test", 0);
        let context = Context { items, blocks, level: &level };
        let transform = Transform {
            position: Vec3::new(5.0, -200.0, 5.0),
            ..Transform::default()
        };
        let components = (
            &transform,
            &DimensionId(0),
            &Gamemode::Survival,
            &PlayerInventory::new(),
            None,
            &Health::with_current(0.0),
            &Hunger::default(),
            &Effects::default(),
            &Experience::default(),
            None,
        );

        let alive = snapshot(false, components, &context);
        let dead = snapshot(true, components, &context);

        assert_eq!(alive.position, Some(transform.position));
        assert!(dead.position.is_some_and(|position| position.y > 0.0));
        assert_eq!(dead.vitals.health, Some(Health::default().max()));
    }
}
