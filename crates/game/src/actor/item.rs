use crate::actor::kind::{ActorKind, SpawnContext, base_tag, read_spawn_context};
use crate::actor::physics::Physics;
use crate::actor::query::ActorView;
use crate::actor::spatial::{Bucket, around, bucket, buckets, for_each_nearby_pair};
use crate::actor::ticking::{Active, Persistent};
use crate::actor::viewers::{ActorHidden, ActorShown, Despawn, NetworkOffset, Viewers};
use crate::block::BlockId;
use crate::block::component::loot_component::LootComponent;
use crate::block_edit::{BlockBroken, BlockDestroyed, held_tool};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::{InventoryActivity, PlayerInventory, picked_item};
use crate::item::ItemTaken;
use crate::item::item_data::ItemData;
use crate::item::item_entity::{DESPAWN_TICKS, ItemEntity, within_pickup_reach};
use crate::item::item_stack::ItemStack;
use crate::level::levels;
use crate::level::{DimensionId, LevelStates};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, Dead, PlayerDied};
use crate::player::tool::mining;
use crate::player::{NoPickup, Player};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Local, Mut, Query, Res, ResMut, With, Without, World};
use glam::{Vec2, Vec3};
use std::collections::HashSet;
use std::f32::consts::TAU;

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemStackChanged {
    pub item_entity: Entity,
    pub runtime_id: u64,
    pub count: u16,
}

const MERGE_INTERVAL_TICKS: u32 = 10;
const MERGE_REACH: f32 = 0.5;
const THROW_BELOW_EYES: f32 = 0.3;
const THROW_SPEED: f32 = 0.3;

pub const ITEM_IDENTIFIER: &str = crate::protocol::identifiers::ITEM_ACTOR;

fn spawn_item_kind(kind: &ActorKind, commands: &mut Commands, context: SpawnContext) -> Entity {
    kind.spawn_base(commands, &context).insert(NetworkOffset(kind.height / 2.0)).id()
}

pub const ITEM_KIND: ActorKind = ActorKind::new(ITEM_IDENTIFIER, Physics::item().width, Physics::item().height)
    .spawner(spawn_item_kind)
    .physics(Physics::item().gravity, Physics::item().drag)
    .hidden()
    .storage(save_item, load_item);

const CLIENT_LIFESPAN_MARGIN_TICKS: i64 = 100;

#[derive(Component, Default)]
pub struct ClientItemAges(Vec<(Entity, i64)>);

pub fn renew_client_item_lifespans(
    server: Res<ServerState>,
    mut items: Query<(Entity, &ActorId, &Viewers, &mut ClientItemAges), With<ItemEntity>>,
    mut hidden: MessageWriter<ActorHidden>,
    mut shown: MessageWriter<ActorShown>,
) {
    let tick = server.tick();
    let renew_after = i64::from(DESPAWN_TICKS) - CLIENT_LIFESPAN_MARGIN_TICKS;
    for (entity, actor, viewers, mut ages) in &mut items {
        ages.0.retain(|(viewer, _)| viewers.0.contains(viewer));
        for viewer in &viewers.0 {
            if !ages.0.iter().any(|(known, _)| known == viewer) {
                ages.0.push((*viewer, tick));
            }
        }
        for (viewer, since) in ages.0.iter_mut().filter(|(_, since)| tick - *since >= renew_after) {
            hidden.write(ActorHidden {
                viewer: *viewer,
                unique_id: actor.unique_id,
            });
            shown.write(ActorShown { actor: entity, viewer: *viewer });
            *since = tick;
        }
    }
}

pub fn spawn_item(commands: &mut Commands, server_state: &mut ServerState, item: ItemEntity, center: Vec3, dimension: DimensionId) -> Entity {
    let jitter = || rand::random::<f32>() * 0.5 - 0.25;
    let position = center + Vec3::new(jitter(), jitter() - Physics::item().height / 2.0, jitter());
    let velocity = Vec3::new(rand::random::<f32>() * 0.2 - 0.1, 0.2, rand::random::<f32>() * 0.2 - 0.1);
    spawn_item_at(commands, server_state, item, position, velocity, dimension)
}

/// Like `spawn_item`, but the item starts exactly where and how fast you say.
pub fn spawn_item_at(commands: &mut Commands, server_state: &mut ServerState, item: ItemEntity, position: Vec3, velocity: Vec3, dimension: DimensionId) -> Entity {
    let mut context = SpawnContext::new(server_state, position, dimension);
    context.velocity = velocity;
    let entity = ITEM_KIND.spawn_with(commands, context);
    commands.entity(entity).insert(item);
    entity
}

pub fn save_item(world: &World, entity: Entity) -> Option<nbtx::Value> {
    let entity = world.get_entity(entity).ok()?;
    let (item, actor, transform) = (entity.get::<ItemEntity>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let stack = item.stack();
    let name = world.resource::<ItemRegistry>().items().iter().find(|definition| definition.runtime_id == stack.id)?.identifier.clone();

    let mut item_tag = nbtx::Compound::new();
    item_tag.insert("Name".into(), nbtx::Value::String(name.as_str().into()));
    item_tag.insert("Count".into(), nbtx::Value::Byte(stack.count.min(i8::MAX as u16) as i8));
    item_tag.insert("Damage".into(), nbtx::Value::Short(stack.meta as i16));
    item_tag.insert("WasPickedUp".into(), nbtx::Value::Byte(0));
    if let Some(data) = &stack.data {
        item_tag.insert("tag".into(), nbtx::Value::Compound(data.to_tag()));
    }
    if stack.block_runtime_id != 0
        && let Some(permutation) = world.resource::<BlockRegistry>().get_permutation(BlockId(stack.block_runtime_id))
    {
        item_tag.insert("Block".into(), permutation.to_nbt());
    }

    let on_ground = entity.get::<Physics>().is_some_and(|physics| physics.on_ground);
    let mut tag = base_tag(ITEM_IDENTIFIER, actor, transform, on_ground, ITEM_KIND.height / 2.0);
    tag.insert("Age".into(), nbtx::Value::Short(item.age().min(i16::MAX as u32) as i16));
    tag.insert("PickupDelay".into(), nbtx::Value::Short(item.pickup_delay().min(i16::MAX as u32) as i16));
    tag.insert("Item".into(), nbtx::Value::Compound(item_tag));
    Some(nbtx::Value::Compound(tag))
}

pub fn load_item(world: &mut World, nbt: &nbtx::Value, dimension: DimensionId) -> Option<Entity> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    let nbtx::Value::Compound(item_tag) = tag.get("Item".as_bytes())? else { return None };
    let nbtx::Value::String(name) = item_tag.get("Name".as_bytes())? else { return None };
    let items = world.resource::<ItemRegistry>();
    let id = items.get(&name.to_string())?;
    let count = match item_tag.get("Count".as_bytes()) {
        Some(nbtx::Value::Byte(count)) => ((*count).max(1) as u16).min(items.max_stack_size(id)),
        _ => 1,
    };
    let meta = match item_tag.get("Damage".as_bytes()) {
        Some(nbtx::Value::Short(damage)) => (*damage).max(0) as u32,
        _ => 0,
    };
    let block_runtime_id = match item_tag.get("Block".as_bytes()) {
        Some(nbtx::Value::Compound(block)) => levels::default_level(world).resolve_block_tag(block).unwrap_or(0),
        _ => 0,
    };
    let short = |key: &str| match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Short(value)) => (*value).max(0) as u32,
        _ => 0,
    };
    let data = match item_tag.get("tag".as_bytes()) {
        Some(nbtx::Value::Compound(user_data)) => Some(ItemData::from_tag(user_data)),
        _ => None,
    };
    let stack = ItemStack {
        id,
        count,
        meta,
        block_runtime_id,
        data: None,
    }
    .with_data(data);
    let context = read_spawn_context(world, tag, dimension, ITEM_KIND.height / 2.0)?;
    let entity = ITEM_KIND.spawn_in_world(world, context);
    world.entity_mut(entity).insert(ItemEntity::restore(stack, short("Age"), short("PickupDelay")));
    Some(entity)
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NoBlockDrops;

pub fn spawn_block_drops(
    mut reader: MessageReader<BlockBroken>,
    players: Query<(&Gamemode, Has<NoBlockDrops>, &PlayerInventory)>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for msg in reader.read() {
        let Ok((gamemode, no_drops, inventory)) = players.get(msg.entity) else { continue };
        if *gamemode == Gamemode::Creative || no_drops {
            continue;
        }
        let identifier = blocks.get_permutation(msg.block_id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
        if !mining(identifier, held_tool(inventory, &items)).can_harvest {
            continue;
        }
        if let Some(stack) = block_drop(&blocks, &items, msg.block_id) {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), msg.position.as_vec3() + Vec3::splat(0.5), msg.dimension);
        }
    }
}

pub fn spawn_destroyed_block_drops(mut reader: MessageReader<BlockDestroyed>, blocks: Res<BlockRegistry>, items: Res<ItemRegistry>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for message in reader.read() {
        if let Some(stack) = block_drop(&blocks, &items, message.block_id) {
            spawn_item(
                &mut commands,
                &mut server_state,
                ItemEntity::new(stack),
                message.position.as_vec3() + Vec3::splat(0.5),
                message.dimension,
            );
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct MobDrop {
    pub item: &'static str,
    pub min: u8,
    pub max: u8,
}

impl MobDrop {
    pub const fn new(item: &'static str, min: u8, max: u8) -> Self {
        Self { item, min, max }
    }

    pub fn roll(&self) -> u8 {
        if self.max <= self.min { self.min } else { rand::random_range(self.min..=self.max) }
    }
}

type SlainDropper = (&'static Transform, &'static DimensionId, &'static MobDrop);
type SlainMobFilter = (With<Dead>, Without<Player>, Without<Despawn>);

pub fn spawn_mob_drops(
    mut reader: MessageReader<DamageDealt>,
    mobs: Query<SlainDropper, SlainMobFilter>,
    items: Option<Res<ItemRegistry>>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Some(items) = items else { return };
    for dealt in reader.read() {
        let Ok((transform, dimension, drop)) = mobs.get(dealt.entity) else { continue };
        let count = drop.roll();
        let Some(id) = items.get(drop.item) else { continue };
        if count == 0 {
            continue;
        }
        let stack = ItemStack {
            id,
            count: u16::from(count),
            meta: 0,
            block_runtime_id: 0,
            data: None,
        };
        spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), transform.position + Vec3::new(0.0, 0.3, 0.0), *dimension);
    }
}

pub fn spawn_player_drops(mut reader: MessageReader<InventoryActivity>, players: Query<(&Transform, &ChunkView)>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for message in reader.read() {
        let InventoryActivity::Dropped { entity, stack, randomly } = message else { continue };
        let Ok((transform, view)) = players.get(*entity) else { continue };
        let position = transform.position - Vec3::new(0.0, THROW_BELOW_EYES, 0.0);
        let velocity = if *randomly { scatter_velocity() } else { throw_velocity(transform.rotation) };
        spawn_item_at(&mut commands, &mut server_state, ItemEntity::thrown(stack.clone()), position, velocity, view.dimension);
    }
}

pub fn drops_on_death(gamemode: Gamemode, keep_inventory: bool) -> bool {
    !keep_inventory && matches!(gamemode, Gamemode::Survival | Gamemode::Adventure)
}

type Dying<'a> = (&'a Transform, &'a ChunkView, &'a Gamemode, &'a mut PlayerInventory);

pub fn drop_inventory_on_death(mut deaths: MessageReader<PlayerDied>, states: LevelStates, mut players: Query<Dying>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for death in deaths.read() {
        let Ok((transform, view, gamemode, mut inventory)) = players.get_mut(death.entity) else {
            continue;
        };
        if !drops_on_death(*gamemode, states.state_or_default(view.dimension).rules.keep_inventory) {
            continue;
        }

        let position = transform.position - Vec3::new(0.0, THROW_BELOW_EYES, 0.0);
        for stack in inventory.take_death_drops() {
            spawn_item_at(&mut commands, &mut server_state, ItemEntity::thrown(stack), position, scatter_velocity(), view.dimension);
        }
    }
}

/// Sends the item off where the player is looking, a bit upwards and with a little wobble so a
/// pile of drops doesn't stack up on one spot.
fn throw_velocity(rotation: Vec2) -> Vec3 {
    let (pitch, yaw) = (rotation.x.to_radians(), rotation.y.to_radians());
    let (angle, wobble) = (rand::random::<f32>() * TAU, rand::random::<f32>() * 0.02);

    Vec3::new(
        -yaw.sin() * pitch.cos() * THROW_SPEED + angle.cos() * wobble,
        -pitch.sin() * THROW_SPEED + 0.1 + (rand::random::<f32>() - rand::random::<f32>()) * 0.1,
        yaw.cos() * pitch.cos() * THROW_SPEED + angle.sin() * wobble,
    )
}

fn scatter_velocity() -> Vec3 {
    let (angle, speed) = (rand::random::<f32>() * TAU, rand::random::<f32>() * 0.5);
    Vec3::new(-angle.sin() * speed, 0.2, angle.cos() * speed)
}

/// The stack a broken block leaves behind, following its `LootComponent` when it has one.
pub fn block_drop(blocks: &BlockRegistry, items: &ItemRegistry, block_id: BlockId) -> Option<ItemStack> {
    let Some(loot) = blocks.get_components(block_id).and_then(|components| components.get::<LootComponent>()) else {
        return picked_item(blocks, items, block_id);
    };
    let identifier = loot.item.as_deref()?;

    Some(ItemStack {
        id: items.get(identifier)?,
        count: 1,
        meta: 0,
        block_runtime_id: blocks.get_block_id(identifier).map_or(0, BlockId::raw),
        data: None,
    })
}

pub fn tick_item_entities(mut items: Query<(Entity, &mut ItemEntity, Has<Persistent>), (Without<Despawn>, With<Active>)>, mut commands: Commands) {
    for (entity, mut item, persistent) in &mut items {
        item.tick_pickup_delay();
        if !persistent && item.tick_age() {
            commands.entity(entity).insert(Despawn);
        }
    }
}

type MergeItem<'a> = (Entity, &'a mut ItemEntity, &'a ActorId, &'a Transform, &'a DimensionId);
type MergingItem<'a> = (Entity, Mut<'a, ItemEntity>, &'a ActorId, &'a Transform, &'a DimensionId);

pub fn merge_item_entities(
    mut items: Query<MergeItem, (Without<Despawn>, With<Active>)>,
    registry: Res<ItemRegistry>,
    mut changed: MessageWriter<ItemStackChanged>,
    mut commands: Commands,
    mut ticks: Local<u32>,
) {
    *ticks += 1;
    if *ticks < MERGE_INTERVAL_TICKS {
        return;
    }
    *ticks = 0;

    let located: Vec<(Entity, Bucket)> = items.iter().map(|(entity, _, _, transform, dimension)| (entity, bucket(*dimension, transform.position))).collect();
    let mut removed = HashSet::new();
    for_each_nearby_pair(&located, |first, second| {
        if removed.contains(&first) || removed.contains(&second) {
            return;
        }
        let Ok([first_item, second_item]) = items.get_many_mut([first, second]) else { return };
        if let Some(emptied) = merge_pair(first_item, second_item, &registry, &mut changed) {
            removed.insert(emptied);
            commands.entity(emptied).insert(Despawn);
        }
    });
}

fn merge_pair(first: MergingItem, second: MergingItem, registry: &ItemRegistry, changed: &mut MessageWriter<ItemStackChanged>) -> Option<Entity> {
    let ((first_entity, mut first_item, first_actor, first_transform, _), (second_entity, mut second_item, second_actor, second_transform, _)) = (first, second);
    let (size, reach) = (Physics::item().height, Physics::item().width + MERGE_REACH);
    let (a, b) = (first_transform.position, second_transform.position);
    if (a.x - b.x).abs() > reach || (a.z - b.z).abs() > reach || (a.y - b.y).abs() >= size || !first_item.stack().is_same(&second_item.stack()) {
        return None;
    }

    let first_is_target = first_item.stack().count >= second_item.stack().count;
    let (target, source, target_entity, target_actor, source_actor, source_entity) = if first_is_target {
        (&mut *first_item, &mut *second_item, first_entity, first_actor, second_actor, second_entity)
    } else {
        (&mut *second_item, &mut *first_item, second_entity, second_actor, first_actor, first_entity)
    };
    if target.absorb(source, registry.max_stack_size(target.stack().id)) == 0 {
        return None;
    }
    changed.write(ItemStackChanged {
        item_entity: target_entity,
        runtime_id: target_actor.runtime_id,
        count: target.stack().count,
    });
    if source.stack().count == 0 {
        return Some(source_entity);
    }
    changed.write(ItemStackChanged {
        item_entity: source_entity,
        runtime_id: source_actor.runtime_id,
        count: source.stack().count,
    });
    None
}

type PickupPlayer = (Entity, &'static mut PlayerInventory, &'static ActorId, ActorView, &'static ChunkView, &'static Gamemode);
type PickupItem = (Entity, &'static ItemEntity, &'static ActorId, &'static Transform, &'static DimensionId);

pub fn handle_item_pickup(
    mut players: Query<PickupPlayer, (Without<Dead>, Without<NoPickup>)>,
    items: Query<PickupItem, Without<Despawn>>,
    registry: Res<ItemRegistry>,
    sessions: Query<&Session>,
    mut writer: MessageWriter<ItemTaken>,
    mut commands: Commands,
) {
    if items.is_empty() {
        return;
    }
    let nearby = buckets(items.iter().map(|(entity, _, _, transform, dimension)| (entity, bucket(*dimension, transform.position))));
    let mut claimed = HashSet::new();

    for (player, mut inventory, player_actor, player_body, view, gamemode) in &mut players {
        if !gamemode.allows_interaction() || sessions.get(player).is_ok_and(|session| session.get_state() != SessionState::Play) {
            continue;
        }

        let feet = player_body.feet();
        let mut changed = false;

        for &entity in around(bucket(view.dimension, feet)).filter_map(|cell| nearby.get(&cell)).flatten() {
            let Ok((entity, item, item_actor, item_transform, dimension)) = items.get(entity) else { continue };
            if claimed.contains(&entity) || !item.can_be_picked_up() || !within_pickup_reach(item_transform.position, feet) {
                continue;
            }
            if !inventory.main_mut().add(item.stack(), registry.max_stack_size(item.stack().id)) {
                continue;
            }

            claimed.insert(entity);
            changed = true;
            commands.entity(entity).insert(Despawn);
            writer.write(ItemTaken {
                item_entity: entity,
                dimension_id: *dimension,
                item_unique_id: item_actor.unique_id,
                item_runtime_id: item_actor.runtime_id,
                player_runtime_id: player_actor.runtime_id,
            });
        }

        if changed {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chorus_vanilla_data::VanillaBlocks;

    #[test]
    fn an_item_is_shown_again_before_the_client_despawns_it_on_its_own() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(ServerState::new());
        world.init_resource::<Messages<ActorHidden>>();
        world.init_resource::<Messages<ActorShown>>();
        let viewer = world.spawn_empty().id();
        let item = world
            .spawn((
                ItemEntity::new(ItemStack::default()),
                ActorId { unique_id: 7, runtime_id: 7 },
                Viewers([viewer].into_iter().collect()),
                ClientItemAges::default(),
            ))
            .id();
        let run = |world: &mut World, ticks: i64| {
            for _ in 0..ticks {
                world.resource_mut::<ServerState>().advance_tick();
            }
            world.run_system_once(renew_client_item_lifespans).unwrap();
            (
                world.resource_mut::<Messages<ActorHidden>>().drain().count(),
                world.resource_mut::<Messages<ActorShown>>().drain().count(),
            )
        };
        assert_eq!(run(&mut world, 0), (0, 0));
        assert_eq!(run(&mut world, i64::from(DESPAWN_TICKS) - CLIENT_LIFESPAN_MARGIN_TICKS - 1), (0, 0));
        assert_eq!(run(&mut world, 1), (1, 1));
        assert_eq!(run(&mut world, 1), (0, 0));
        assert!(world.get::<ClientItemAges>(item).is_some());
    }

    fn sample_data() -> ItemData {
        let mut data = ItemData {
            damage: 12,
            custom_name: Some("Named".to_string()),
            repair_cost: 3,
            ..ItemData::default()
        };
        data.enchant(crate::item::item_data::enchantment::SHARPNESS, 2);
        data
    }
    use crate::actor::kind::ActorRegistry;
    use crate::actor::storage::save_all_actors;
    use crate::level::dimension_type::DimensionType;
    use crate::level::{DefaultLevel, Level};
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn items_round_trip_through_storage() {
        let directory = std::env::temp_dir().join(format!("chorus_actor_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(ServerState::new());
        let mut kinds = ActorRegistry::default();
        kinds.register(ITEM_KIND);
        world.insert_resource(kinds);
        let (level, _) = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));

        let stone = world.resource::<BlockRegistry>().get_block_id("minecraft:stone").unwrap();
        let stack = ItemStack {
            id: world.resource::<ItemRegistry>().get("minecraft:stone").unwrap(),
            count: 12,
            meta: 0,
            block_runtime_id: stone.raw(),
            data: Some(Box::new(sample_data())),
        };
        let actor = ActorId { unique_id: 42, runtime_id: 7 };
        let position = Vec3::new(20.5, 64.0, -3.25);
        let context = SpawnContext {
            actor,
            position,
            rotation: Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: DimensionId(0),
        };
        let entity = ITEM_KIND.spawn_in_world(&mut world, context);
        world.entity_mut(entity).insert(ItemEntity::restore(stack.clone(), 100, 0));

        save_all_actors(&mut world);
        world.despawn(entity);
        let saved = crate::level::levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap();
        assert_eq!(saved.len(), 1);

        let loaded = load_item(&mut world, &saved[0], DimensionId(0)).expect("item loads");
        let loaded = world.entity(loaded);
        let item = loaded.get::<ItemEntity>().unwrap();
        assert_eq!((item.stack(), item.age()), (stack, 100));
        assert_eq!(loaded.get::<ActorId>().unwrap().unique_id, 42);
        assert!((loaded.get::<Transform>().unwrap().position - position).length() < 1e-5);

        let moved = loaded.id();
        world.get_mut::<Transform>(moved).unwrap().position = Vec3::new(40.0, 64.0, 40.0);
        save_all_actors(&mut world);
        assert!(
            crate::level::levels::default_storage_mut(&mut world)
                .unwrap()
                .load_entities(DimensionType::Overworld, 1, -1)
                .unwrap()
                .is_empty(),
            "the old chunk no longer lists it"
        );
        assert_eq!(
            crate::level::levels::default_storage_mut(&mut world)
                .unwrap()
                .load_entities(DimensionType::Overworld, 2, 2)
                .unwrap()
                .len(),
            1
        );

        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    fn dropped(world: &mut World, id: i16, count: u16, position: Vec3, dimension: DimensionId) -> Entity {
        let stack = ItemStack { id, count, ..ItemStack::default() };
        world
            .spawn((
                ItemEntity::new(stack),
                ActorId { unique_id: 0, runtime_id: 0 },
                Transform::at(position),
                dimension,
                crate::actor::ticking::Active,
            ))
            .id()
    }

    #[test]
    fn an_old_item_despawns_unless_it_is_persistent() {
        let mut world = World::new();
        let expiring = dropped(&mut world, 5, 1, Vec3::ZERO, DimensionId(0));
        let kept = dropped(&mut world, 5, 1, Vec3::ZERO, DimensionId(0));
        world.entity_mut(kept).insert(Persistent);
        let stack = ItemStack {
            id: 5,
            count: 1,
            ..ItemStack::default()
        };
        for entity in [expiring, kept] {
            world.entity_mut(entity).insert(ItemEntity::restore(stack.clone(), DESPAWN_TICKS - 1, 0));
        }
        world.run_system_once(tick_item_entities).unwrap();
        assert!(world.get::<Despawn>(expiring).is_some());
        assert!(world.get::<Despawn>(kept).is_none());
        assert_eq!(world.get::<ItemEntity>(kept).unwrap().age(), DESPAWN_TICKS - 1);
    }

    #[test]
    fn items_merge_across_bucket_edges_but_not_across_dimensions_or_far_away() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.init_resource::<bevy_ecs::message::Messages<ItemStackChanged>>();
        let stick = world.resource::<ItemRegistry>().get("minecraft:stick").unwrap();
        let target = dropped(&mut world, stick, 3, Vec3::new(1.9, 64.0, 0.5), DimensionId(0));
        let source = dropped(&mut world, stick, 2, Vec3::new(2.1, 64.0, 0.5), DimensionId(0));
        let nether = dropped(&mut world, stick, 1, Vec3::new(2.0, 64.0, 0.5), DimensionId(1));
        let far = dropped(&mut world, stick, 1, Vec3::new(10.0, 64.0, 0.5), DimensionId(0));

        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems(merge_item_entities);
        for _ in 0..MERGE_INTERVAL_TICKS {
            schedule.run(&mut world);
        }

        assert_eq!(world.get::<ItemEntity>(target).unwrap().stack().count, 5);
        assert!(world.get::<Despawn>(source).is_some());
        assert!(world.get::<Despawn>(nether).is_none());
        assert!(world.get::<Despawn>(far).is_none());
    }

    #[test]
    fn a_player_marked_no_pickup_leaves_items_on_the_ground() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.init_resource::<bevy_ecs::message::Messages<ItemTaken>>();
        let stick = world.resource::<ItemRegistry>().get("minecraft:stick").unwrap();
        let item = world
            .spawn((
                ItemEntity::restore(
                    ItemStack {
                        id: stick,
                        count: 1,
                        ..ItemStack::default()
                    },
                    0,
                    0,
                ),
                ActorId { unique_id: 2, runtime_id: 2 },
                Transform::at(Vec3::new(0.5, 64.0, 0.5)),
                DimensionId(0),
            ))
            .id();
        let player = world
            .spawn((
                Player,
                NoPickup,
                ActorId { unique_id: 1, runtime_id: 1 },
                Transform::at(Vec3::new(0.5, 64.0, 0.5)),
                PlayerInventory::default(),
            ))
            .id();

        world.run_system_once(handle_item_pickup).unwrap();
        assert!(world.get::<Despawn>(item).is_none());

        world.entity_mut(player).remove::<NoPickup>();
        world.run_system_once(handle_item_pickup).unwrap();
        assert!(world.get::<Despawn>(item).is_some());
    }
}
