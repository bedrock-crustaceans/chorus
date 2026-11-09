use crate::Tick;
use crate::actor::item::spawn_item;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::level::level::Level;
use crate::level::player_data::{slots_from_nbt, slots_to_nbt};
use crate::network::BedrockProtocol;
use crate::network::handler::inventory::{InventoryMessage, send_inventory};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::player::inventory::Inventory;
use crate::player::persistence::{restore_slots, stored_slots};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::world::block::BlockBreakMessage;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{BlockEventPacket, ContainerOpenPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource};
use glam::{IVec3, Vec3};
use std::collections::HashMap;

pub const CHEST_IDENTIFIER: &str = "minecraft:chest";
pub const CHEST_SIZE: usize = 27;
pub const CONTAINER_WINDOW: ContainerID = ContainerID(2);
pub const CONTAINER_REACH: f32 = 8.0;

const CHEST_BLOCK_ENTITY: &str = "Chest";
const LID_EVENT: i32 = 1;

pub type ContainerKey = (i32, IVec3);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenContainer {
    pub window: ContainerID,
    pub dimension: i32,
    pub position: IVec3,
}

impl OpenContainer {
    pub fn key(&self) -> ContainerKey {
        (self.dimension, self.position)
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenContainerRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ContainerClosedMessage {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEventMessage {
    pub dimension_id: i32,
    pub position: IVec3,
    pub event_type: i32,
    pub value: i32,
}

/// Chests that someone has open, keyed by dimension and position. The chunk's block entity list
/// is the persistent copy: a chest is read from it when first opened and written back to it
/// after every change.
#[derive(Resource, Default)]
pub struct ContainerStore {
    chests: HashMap<ContainerKey, Inventory>,
    changed: Vec<(ContainerKey, Entity)>,
}

impl ContainerStore {
    pub fn get(&self, key: &ContainerKey) -> Option<&Inventory> {
        self.chests.get(key)
    }

    pub fn get_mut(&mut self, key: &ContainerKey) -> Option<&mut Inventory> {
        self.chests.get_mut(key)
    }

    pub fn mark_changed(&mut self, key: ContainerKey, by: Entity) {
        self.changed.push((key, by));
    }
}

pub fn is_chest(blocks: &BlockRegistry, block_id: i32) -> bool {
    blocks.get_permutation(block_id).is_some_and(|permutation| permutation.get_identifier() == CHEST_IDENTIFIER)
}

fn chest_at(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> bool {
    level.get_block(dimension, position.x, position.y, position.z, 0).is_some_and(|block| is_chest(blocks, block))
}

fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

pub fn chest_to_nbt(position: IVec3, inventory: &Inventory, items: &ItemRegistry, blocks: &BlockRegistry) -> nbtx::Value {
    let mut tag = nbtx::Compound::new();
    tag.insert("id".into(), nbtx::Value::String(CHEST_BLOCK_ENTITY.into()));
    tag.insert("x".into(), nbtx::Value::Int(position.x));
    tag.insert("y".into(), nbtx::Value::Int(position.y));
    tag.insert("z".into(), nbtx::Value::Int(position.z));
    tag.insert("isMovable".into(), nbtx::Value::Byte(1));
    tag.insert("Items".into(), slots_to_nbt(&stored_slots(inventory, items, blocks)));
    nbtx::Value::Compound(tag)
}

pub fn chest_from_nbt(nbt: &nbtx::Value, items: &ItemRegistry, level: &Level) -> Inventory {
    let mut inventory = Inventory::new(CHEST_SIZE);
    if let nbtx::Value::Compound(tag) = nbt {
        restore_slots(&slots_from_nbt(tag, "Items"), &mut inventory, items, level);
    }
    inventory
}

fn load_chest(level: &Level, items: &ItemRegistry, dimension: i32, position: IVec3) -> Inventory {
    level
        .dimension(dimension)
        .and_then(|dimension| dimension.get_block_entity(position.x, position.y, position.z))
        .map_or_else(|| Inventory::new(CHEST_SIZE), |nbt| chest_from_nbt(nbt, items, level))
}

pub fn open_container_packets(session: &mut Session, actor: &ActorId, open: &OpenContainer, inventory: &Inventory) {
    session.send(BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id: open.window,
            container_type: ContainerType::Container,
            position: NetworkBlockPosition {
                x: open.position.x,
                y: open.position.y,
                z: open.position.z,
            },
            target_actor_id: ActorUniqueID(actor.unique_id),
        }
        .into(),
    ));
    send_inventory(session, inventory, open.window, ContainerEnumName::LevelEntityContainer);
}

fn send_close(session: &mut Session, window: ContainerID) {
    session.send(BedrockProtocol::ContainerClosePacket(
        ContainerClosePacket {
            container_id: window,
            container_type: ContainerType::Container,
            server_initiated_close: true,
        }
        .into(),
    ));
}

type Opening = (
    Entity,
    &'static mut Session,
    &'static Transform,
    &'static ChunkView,
    &'static ActorId,
    Has<Dead>,
    Option<&'static OpenContainer>,
);

#[allow(clippy::too_many_arguments)]
pub fn open_containers(
    mut requests: MessageReader<OpenContainerRequest>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut store: ResMut<ContainerStore>,
    mut players: Query<Opening>,
    mut commands: Commands,
    mut lids: MessageWriter<BlockEventMessage>,
    mut closed: MessageWriter<ContainerClosedMessage>,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for request in requests.read() {
        let Ok((entity, mut session, transform, view, actor, dead, current)) = players.get_mut(request.entity) else {
            continue;
        };
        let (dimension, position) = (request.dimension, request.position);
        let valid = !dead && session.get_state() == SessionState::Play && view.dimension == dimension && within_reach(transform, position) && chest_at(&level, &blocks, dimension, position);
        if !valid {
            continue;
        }

        let open = OpenContainer {
            window: CONTAINER_WINDOW,
            dimension,
            position,
        };
        if let Some(current) = current {
            if *current == open {
                continue;
            }
            send_close(&mut session, current.window);
            closed.write(ContainerClosedMessage {
                entity,
                dimension: current.dimension,
                position: current.position,
            });
            inventory_writer.write(InventoryMessage::Closed {
                entity,
                container_id: current.window.0 as u32,
            });
        }

        let inventory = store.chests.entry(open.key()).or_insert_with(|| load_chest(&level, &items, dimension, position));
        open_container_packets(&mut session, actor, &open, inventory);
        commands.entity(entity).insert(open);
        lids.write(BlockEventMessage {
            dimension_id: dimension,
            position,
            event_type: LID_EVENT,
            value: 1,
        });
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub fn close_unreachable_containers(
    mut players: Query<(Entity, &mut Session, &Transform, &ChunkView, &OpenContainer)>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    mut commands: Commands,
    mut closed: MessageWriter<ContainerClosedMessage>,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for (entity, mut session, transform, view, open) in &mut players {
        let reachable = view.dimension == open.dimension && within_reach(transform, open.position) && chest_at(&level, &blocks, open.dimension, open.position);
        if reachable {
            continue;
        }

        send_close(&mut session, open.window);
        commands.entity(entity).remove::<OpenContainer>();
        closed.write(ContainerClosedMessage {
            entity,
            dimension: open.dimension,
            position: open.position,
        });
        inventory_writer.write(InventoryMessage::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub fn settle_closed_containers(mut reader: MessageReader<ContainerClosedMessage>, viewers: Query<(Entity, &OpenContainer)>, mut lids: MessageWriter<BlockEventMessage>) {
    let closing: Vec<ContainerClosedMessage> = reader.read().copied().collect();
    for message in &closing {
        let key = (message.dimension, message.position);
        let watched = viewers.iter().any(|(entity, open)| open.key() == key && !closing.iter().any(|closed| closed.entity == entity));
        if !watched {
            lids.write(BlockEventMessage {
                dimension_id: message.dimension,
                position: message.position,
                event_type: LID_EVENT,
                value: 0,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn drop_broken_containers(
    mut reader: MessageReader<BlockBreakMessage>,
    views: Query<&ChunkView>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut store: ResMut<ContainerStore>,
    mut level: ResMut<Level>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for message in reader.read() {
        if !is_chest(&blocks, message.block_id) {
            continue;
        }
        let Ok(view) = views.get(message.entity) else { continue };
        let (dimension, position) = (view.dimension, message.position);

        let inventory = store.chests.remove(&(dimension, position)).unwrap_or_else(|| load_chest(&level, &items, dimension, position));
        store.changed.retain(|(key, _)| *key != (dimension, position));
        if let Some(dimension) = level.dimension_mut(dimension) {
            dimension.remove_block_entity(position.x, position.y, position.z);
        }

        for stack in inventory.slots().iter().filter(|stack| !stack.is_empty()) {
            spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack.clone()), position.as_vec3() + Vec3::splat(0.5), dimension);
        }
    }
}

pub fn persist_containers(
    mut store: ResMut<ContainerStore>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    viewers: Query<(Entity, &OpenContainer)>,
    mut sessions: Query<&mut Session>,
) {
    let changes = std::mem::take(&mut store.changed);
    for (index, &(key, by)) in changes.iter().enumerate() {
        if changes[..index].iter().any(|&(earlier, earlier_by)| earlier == key && earlier_by == by) {
            continue;
        }
        let Some(inventory) = store.chests.get(&key) else { continue };
        let (dimension, position) = key;

        if let Some(dimension) = level.dimension_mut(dimension) {
            dimension.set_block_entity(position.x, position.y, position.z, chest_to_nbt(position, inventory, &items, &blocks));
        }

        for (viewer, open) in &viewers {
            if open.key() != key || viewer == by {
                continue;
            }
            if let Ok(mut session) = sessions.get_mut(viewer) {
                send_inventory(&mut session, inventory, open.window, ContainerEnumName::LevelEntityContainer);
            }
        }
    }

    store.chests.retain(|key, _| viewers.iter().any(|(_, open)| open.key() == *key));
}

pub fn broadcast_block_events(mut reader: MessageReader<BlockEventMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }

            session.send(BedrockProtocol::BlockEventPacket(
                BlockEventPacket {
                    block_position: NetworkBlockPosition {
                        x: message.position.x,
                        y: message.position.y,
                        z: message.position.z,
                    },
                    event_type: message.event_type,
                    event_value: message.value,
                }
                .into(),
            ));
        }
    }
}

pub struct ContainerPlugin;

impl Plugin for ContainerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ContainerStore>()
            .add_message::<OpenContainerRequest>()
            .add_message::<ContainerClosedMessage>()
            .add_message::<BlockEventMessage>()
            .add_systems(
                Tick,
                (
                    (persist_containers, drop_broken_containers, close_unreachable_containers, open_containers, settle_closed_containers)
                        .chain()
                        .in_set(GameSet::Actors),
                    broadcast_block_events.in_set(GameSet::Broadcast),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_stack::ItemStack;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    fn registries() -> (ItemRegistry, BlockRegistry) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        (world.remove_resource::<ItemRegistry>().expect("item registry inserted"), blocks)
    }

    #[test]
    fn chest_nbt_roundtrips_items_and_position() {
        let (items, blocks) = registries();
        let apple = items.get("minecraft:apple").expect("apple exists");
        let stone = items.get("minecraft:stone").expect("stone exists");
        let stone_block = blocks.get_block_id("minecraft:stone").unwrap();

        let mut inventory = Inventory::new(CHEST_SIZE);
        inventory.set(
            0,
            ItemStack {
                id: apple,
                count: 12,
                meta: 0,
                block_runtime_id: 0,
                data: None,
            },
        );
        inventory.set(
            26,
            ItemStack {
                id: stone,
                count: 64,
                meta: 0,
                block_runtime_id: stone_block,
                data: Some(Box::new(crate::item::item_data::ItemData {
                    damage: 4,
                    lore: vec!["line".to_string()],
                    ..Default::default()
                })),
            },
        );

        let nbt = chest_to_nbt(IVec3::new(3, 70, -5), &inventory, &items, &blocks);
        let nbtx::Value::Compound(tag) = &nbt else { panic!("chest nbt is a compound") };
        assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String(CHEST_BLOCK_ENTITY.into())));
        assert_eq!(tag.get("x".as_bytes()), Some(&nbtx::Value::Int(3)));
        assert_eq!(tag.get("y".as_bytes()), Some(&nbtx::Value::Int(70)));
        assert_eq!(tag.get("z".as_bytes()), Some(&nbtx::Value::Int(-5)));

        let restored = chest_from_nbt(&nbt, &items, &Level::in_memory("test", 0));
        assert_eq!(restored.size(), CHEST_SIZE);
        assert_eq!(restored.slots(), inventory.slots());
    }

    #[test]
    fn chest_nbt_survives_the_wire_format() {
        let (items, blocks) = registries();
        let apple = items.get("minecraft:apple").expect("apple exists");
        let mut inventory = Inventory::new(CHEST_SIZE);
        inventory.set(
            5,
            ItemStack {
                id: apple,
                count: 3,
                meta: 0,
                block_runtime_id: 0,
                data: None,
            },
        );

        let nbt = chest_to_nbt(IVec3::new(1, 2, 3), &inventory, &items, &blocks);
        let bytes = nbtx::to_le_bytes(&nbt).expect("serializes");
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).expect("deserializes");

        assert_eq!(chest_from_nbt(&decoded, &items, &Level::in_memory("test", 0)).slots(), inventory.slots());
    }

    #[test]
    fn items_in_missing_slots_or_unknown_items_are_skipped() {
        let (items, _) = registries();
        let mut tag = nbtx::Compound::new();
        let mut entry = nbtx::Compound::new();
        entry.insert("Slot".into(), nbtx::Value::Byte(90));
        entry.insert("Name".into(), nbtx::Value::String("minecraft:apple".into()));
        entry.insert("Count".into(), nbtx::Value::Byte(1));
        tag.insert("Items".into(), nbtx::Value::List(nbtx::ValueList::Compound(vec![entry])));

        let restored = chest_from_nbt(&nbtx::Value::Compound(tag), &items, &Level::in_memory("test", 0));

        assert!(restored.slots().iter().all(ItemStack::is_empty));
    }

    #[test]
    fn only_the_chest_block_counts_as_a_chest() {
        let (_, blocks) = registries();
        assert!(!is_chest(&blocks, blocks.get_block_id("minecraft:stone").unwrap()));
        assert!(!is_chest(&blocks, blocks.get_block_id("minecraft:trapped_chest").unwrap()));
        assert!(is_chest(&blocks, blocks.get_block_id("minecraft:chest").unwrap()));
    }
}
