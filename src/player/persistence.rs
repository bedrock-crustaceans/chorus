use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::Level;
use crate::level::player_data::{PlayerData, StoredItem, StoredSlot, StoredVitals};
use crate::level::storage::LevelStorage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::gamemode::Gamemode;
use crate::player::health::Health;
use crate::player::hunger::Hunger;
use crate::player::identity::PlayerIdentity;
use crate::player::inventory::{Inventory, PlayerInventory};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::utils::hash_utils::HashUtils;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, Res, World};
use glam::{Vec2, Vec3};
use tracing::error;

pub struct JoinState {
    pub position: Vec3,
    pub rotation: Vec2,
    pub dimension: i32,
    pub gamemode: Gamemode,
    pub inventory: PlayerInventory,
    pub health: Health,
    pub hunger: Hunger,
}

impl JoinState {
    pub fn for_player(identity: &PlayerIdentity, level: &Level, items: &ItemRegistry) -> Self {
        stored_data(level, identity)
            .filter(|data| level.has_dimension(data.dimension))
            .map_or_else(|| Self::fresh(level), |data| Self::restore(&data, items))
    }

    fn fresh(level: &Level) -> Self {
        Self {
            position: level.spawn.as_vec3() + Vec3::new(0.5, PLAYER_EYE_HEIGHT, 0.5),
            rotation: Vec2::ZERO,
            dimension: 0,
            gamemode: Gamemode::default(),
            inventory: PlayerInventory::new(),
            health: Health::default(),
            hunger: Hunger::default(),
        }
    }

    fn restore(data: &PlayerData, items: &ItemRegistry) -> Self {
        let mut inventory = PlayerInventory::new();
        restore_slots(&data.inventory, inventory.main_mut(), items);
        restore_slots(&data.armor, inventory.armor_mut(), items);
        restore_slots(&data.offhand, inventory.offhand_mut(), items);
        inventory.set_held_slot(data.selected_slot);
        Self {
            position: data.position,
            rotation: data.rotation,
            dimension: data.dimension,
            gamemode: Gamemode::from_id(data.gamemode).unwrap_or_default(),
            inventory,
            health: data.vitals.health.map_or_else(Health::default, Health::with_current),
            hunger: Hunger::restored(data.vitals.food, data.vitals.saturation, data.vitals.exhaustion),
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

fn restore_slots(slots: &[StoredSlot], inventory: &mut Inventory, items: &ItemRegistry) {
    for StoredSlot { slot, item } in slots {
        if let Some(stack) = item_stack(item, items) {
            inventory.set(*slot as usize, stack);
        }
    }
}

fn item_stack(item: &StoredItem, items: &ItemRegistry) -> Option<ItemStack> {
    let block_runtime_id = match &item.block {
        Some(block) => match (block.get("name".as_bytes()), block.get("states".as_bytes())) {
            (Some(nbtx::Value::String(name)), Some(nbtx::Value::Compound(states))) => HashUtils::hash_block_nbt(&name.to_string(), states.clone()),
            (Some(nbtx::Value::String(name)), _) => HashUtils::hash_block_nbt(&name.to_string(), nbtx::Compound::new()),
            _ => 0,
        },
        None => 0,
    };
    Some(ItemStack {
        id: items.get(&item.name)?,
        count: item.count as u16,
        meta: item.damage.max(0) as u32,
        block_runtime_id,
    })
}

fn stored_item(stack: &ItemStack, items: &ItemRegistry, blocks: &BlockRegistry) -> Option<StoredItem> {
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
    })
}

fn stored_slots(inventory: &Inventory, items: &ItemRegistry, blocks: &BlockRegistry) -> Vec<StoredSlot> {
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

type Snapshotted<'a> = (&'a Transform, &'a DimensionId, &'a Gamemode, &'a PlayerInventory, &'a Health, &'a Hunger);

fn snapshot((transform, dimension, gamemode, inventory, health, hunger): Snapshotted, items: &ItemRegistry, blocks: &BlockRegistry) -> PlayerData {
    PlayerData {
        position: transform.position,
        rotation: transform.rotation,
        dimension: dimension.0,
        gamemode: gamemode.id(),
        selected_slot: inventory.held_slot(),
        inventory: stored_slots(inventory.main(), items, blocks),
        armor: stored_slots(inventory.armor(), items, blocks),
        offhand: stored_slots(inventory.offhand(), items, blocks),
        vitals: StoredVitals {
            health: Some(health.current()),
            food: Some(hunger.food),
            saturation: Some(hunger.saturation),
            exhaustion: Some(hunger.exhaustion),
        },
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
    let mut players = world.query::<(&PlayerIdentity, &Transform, &DimensionId, &Gamemode, &PlayerInventory, &Health, &Hunger)>();
    let (Some(items), Some(blocks)) = (world.get_resource::<ItemRegistry>(), world.get_resource::<BlockRegistry>()) else {
        return;
    };
    for (identity, transform, dimension, gamemode, inventory, health, hunger) in players.iter(world) {
        store(&storage, identity, &snapshot((transform, dimension, gamemode, inventory, health, hunger), items, blocks));
    }
    storage.schedule_flush();
}

pub fn save_quitting_players(
    mut quits: MessageReader<PlayerConnectionMessage>,
    players: Query<(&PlayerIdentity, &Transform, &DimensionId, &Gamemode, &PlayerInventory, &Health, &Hunger)>,
    level: Res<Level>,
    items: Res<ItemRegistry>,
    blocks: Res<BlockRegistry>,
) {
    let Some(storage) = level.storage() else { return };
    let mut saved = false;
    for message in quits.read() {
        let PlayerConnectionMessage::Quit { entity, .. } = message else { continue };
        if let Ok((identity, transform, dimension, gamemode, inventory, health, hunger)) = players.get(*entity) {
            store(storage, identity, &snapshot((transform, dimension, gamemode, inventory, health, hunger), &items, &blocks));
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
    use crate::player::Player;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn players_round_trip_through_storage() {
        let directory = std::env::temp_dir().join(format!("chorus_player_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let mut level = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let air_id = world.resource::<BlockRegistry>().get_block_id("minecraft:air").unwrap();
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
        };
        let apple_stack = ItemStack {
            id: world.resource::<ItemRegistry>().get("minecraft:apple").unwrap(),
            count: 3,
            meta: 0,
            block_runtime_id: 0,
        };
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(2, stone_stack);
        inventory.main_mut().set(20, apple_stack);
        inventory.offhand_mut().set(0, apple_stack);
        inventory.armor_mut().set(1, apple_stack);
        inventory.set_held_slot(2);
        let transform = Transform {
            position: Vec3::new(10.5, 80.62, -4.5),
            rotation: Vec2::new(12.0, 90.0),
            ..Transform::default()
        };
        let hunger = Hunger::restored(Some(9.0), Some(2.5), Some(1.25));
        world.spawn((Player, identity.clone(), transform, DimensionId(0), Gamemode::Creative, inventory, Health::with_current(7.5), hunger));

        assert!(storage.load_player(&identity.uuid().to_string()).unwrap().is_none());
        save_players(&mut world);
        storage.flush_blocking().unwrap();

        let level = world.resource::<Level>();
        let joined = JoinState::for_player(&identity, level, world.resource::<ItemRegistry>());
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
        assert_eq!((joined.hunger.food, joined.hunger.saturation, joined.hunger.exhaustion), (9.0, 2.5, 1.25));

        let other = PlayerIdentity::new("Alex".into(), String::new(), None);
        let fresh = JoinState::for_player(&other, level, world.resource::<ItemRegistry>());
        assert_eq!(fresh.gamemode, Gamemode::Survival);
        assert_eq!((fresh.health, fresh.hunger.food), (Health::default(), 20.0));
        assert!(fresh.inventory.main().slots().iter().all(ItemStack::is_empty));

        drop(world);
        drop(storage);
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
            },
        };
        let mut inventory = Inventory::new(4);
        restore_slots(
            &[stored("minecraft:nonexistent_item", 0), stored("minecraft:apple", 99), stored("minecraft:apple", 1)],
            &mut inventory,
            items,
        );
        assert!(inventory.get(0).unwrap().is_empty());
        assert!(!inventory.get(1).unwrap().is_empty());
    }
}
