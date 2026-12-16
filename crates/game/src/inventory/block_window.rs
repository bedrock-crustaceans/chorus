use crate::block::BlockId;
use crate::block::component::window_component::{WindowComponent, WindowKind};
use crate::entity::components::transform::Transform;
use crate::inventory::Inventory;
use crate::inventory::window::{Window, WindowOf, WindowRefreshRequest, open_window};
use crate::level::DimensionId;
use crate::level::{Dimensions, levels};
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityBehaviors, BlockEntityEnv, BlockEntityKey, BlockEntityUpdated, group_by_key};
use bedrock::protocol::v662::packets::ContainerOpenPacket;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_ecs::message::{Message, MessageCursor, MessageReader, MessageWriter, Messages};
use bevy_ecs::prelude::{Component, Entity, Local, Query, Res, ResMut, World};
use bevy_ecs::system::In;
use glam::{IVec3, Vec3};
use std::collections::HashMap;

pub const CONTAINER_REACH: f32 = 8.0;

const BLOCK_CONTAINER_ACTOR: i64 = -1;

pub fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockWindow(pub BlockEntityKey);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairedWith(pub BlockEntityKey);

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockWindowRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
}

pub fn window_kind_at(world: &World, dimension: DimensionId, position: IVec3) -> Option<WindowKind> {
    let block = levels::dimension(world, dimension)?.get_block(position.into(), 0)?;
    world.resource::<BlockRegistry>().component::<WindowComponent>(block).map(|component| component.window.clone())
}

pub fn has_window(blocks: &BlockRegistry, block_id: BlockId) -> bool {
    blocks.component::<WindowComponent>(block_id).is_some()
}

pub fn block_position(position: IVec3) -> NetworkBlockPosition {
    NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    }
}

pub fn keys(world: &World, window: Entity) -> Vec<BlockEntityKey> {
    let own = world.get::<BlockWindow>(window).map(|block| block.0);
    let paired = world.get::<PairedWith>(window).map(|paired| paired.0);
    own.into_iter().chain(paired).collect()
}

pub fn open_block_windows(world: &mut World, mut cursor: Local<MessageCursor<BlockWindowRequest>>) {
    let requests: Vec<BlockWindowRequest> = cursor.read(world.resource::<Messages<BlockWindowRequest>>()).copied().collect();
    for request in requests {
        let viewer = request.entity;
        let reachable = match (world.get::<Transform>(viewer), world.get::<ChunkView>(viewer)) {
            (Some(transform), Some(view)) => view.dimension() == request.dimension && within_reach(transform, request.position),
            _ => false,
        };
        if !reachable {
            continue;
        }
        let Some(kind) = window_kind_at(world, request.dimension, request.position) else {
            continue;
        };
        let key = BlockEntityKey::new(request.dimension, request.position);
        open_window(world, viewer, kind, |window| {
            window.insert(BlockWindow(key));
        });
    }
}

pub fn is_valid(world: &World, window: Entity) -> bool {
    let (Some(BlockWindow(key)), Some(open), Some(viewer)) = (world.get::<BlockWindow>(window), world.get::<Window>(window), world.get::<WindowOf>(window)) else {
        return false;
    };
    let (Some(transform), Some(view)) = (world.get::<Transform>(viewer.0), world.get::<ChunkView>(viewer.0)) else {
        return false;
    };
    view.dimension() == key.dimension && within_reach(transform, key.position) && window_kind_at(world, key.dimension, key.position) == Some(open.kind.clone())
}

pub fn open_stored(world: &mut World, window: Entity) -> bool {
    let keys = keys(world, window);
    let activated = world.run_system_cached_with(activate_pinned, keys).unwrap_or(false);
    activated && stored_inventory(world, window).is_some()
}

fn activate_pinned(
    In(keys): In<Vec<BlockEntityKey>>,
    mut store: ResMut<ActiveBlockEntities>,
    level: Dimensions,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    behaviors: Res<BlockEntityBehaviors>,
) -> bool {
    let env = BlockEntityEnv {
        blocks: &blocks,
        items: &items,
        recipes: &recipes,
        level: &level,
        behaviors: &behaviors,
    };
    if !keys.iter().all(|key| store.activate(env, *key)) {
        return false;
    }
    keys.iter().for_each(|key| store.pin(*key));
    true
}

pub fn stored_inventory(world: &World, window: Entity) -> Option<Inventory> {
    let store = world.resource::<ActiveBlockEntities>();
    let BlockWindow(lead) = world.get::<BlockWindow>(window)?;
    match world.get::<PairedWith>(window) {
        Some(PairedWith(follower)) => Some(Inventory::joined(store.inventory(lead)?, store.inventory(follower)?)),
        None => store.inventory(lead).cloned(),
    }
}

pub fn commit_stored(world: &mut World, window: Entity, edited: Inventory) {
    let editor = world.get::<WindowOf>(window).map(|viewer| viewer.0);
    let keys = keys(world, window);
    let mut store = world.resource_mut::<ActiveBlockEntities>();
    match keys[..] {
        [lead, follower] => {
            let lead_size = store.inventory(&lead).map_or(0, Inventory::size);
            let follower_size = store.inventory(&follower).map_or(0, Inventory::size);
            if let Some(inventory) = store.inventory_mut(&lead) {
                *inventory = edited.segment(0, lead_size);
            }
            if let Some(inventory) = store.inventory_mut(&follower) {
                *inventory = edited.segment(lead_size, follower_size);
            }
        }
        [lead] => {
            if let Some(inventory) = store.inventory_mut(&lead) {
                *inventory = edited;
            }
        }
        _ => {}
    }
    if let Some(editor) = editor {
        for key in keys {
            store.mark_edited(key, editor);
        }
    }
}

pub fn co_viewers(world: &World, window: Entity) -> Vec<Entity> {
    let Some(BlockWindow(own)) = world.get::<BlockWindow>(window) else {
        return Vec::new();
    };
    let Some(mut windows) = world.try_query::<(Entity, &BlockWindow)>() else {
        return Vec::new();
    };
    windows.iter(world).filter(|(other, BlockWindow(key))| *other != window && key == own).map(|(other, _)| other).collect()
}

pub fn open_packets(container_type: ContainerType, world: &World, window: Entity) -> Vec<BedrockProtocol> {
    let (Some(open), Some(BlockWindow(anchor))) = (world.get::<Window>(window), world.get::<BlockWindow>(window)) else {
        return Vec::new();
    };
    vec![BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id: open.id,
            container_type,
            position: block_position(anchor.position),
            target_actor_id: ActorUniqueID(BLOCK_CONTAINER_ACTOR),
        }
        .into(),
    )]
}

pub fn close_packets(container_type: ContainerType, world: &World, window: Entity) -> Vec<BedrockProtocol> {
    let Some(open) = world.get::<Window>(window) else {
        return Vec::new();
    };
    vec![BedrockProtocol::ContainerClosePacket(
        ContainerClosePacket {
            container_id: open.id,
            container_type,
            server_initiated_close: true,
        }
        .into(),
    )]
}

pub struct WatchedWindow {
    pub window: Entity,
    pub viewer: Entity,
    pub keys: Vec<BlockEntityKey>,
}

pub fn relay_refreshes(updates: &[BlockEntityUpdated], store: &ActiveBlockEntities, watched: &[WatchedWindow]) -> Vec<WindowRefreshRequest> {
    if updates.is_empty() {
        return Vec::new();
    }
    let windows_by_key = group_by_key(watched.iter().flat_map(|entry| entry.keys.iter().map(move |key| (*key, entry))));
    let mut position: HashMap<Entity, usize> = HashMap::new();
    let mut refreshes: Vec<WindowRefreshRequest> = Vec::new();
    for update in updates {
        if store.state_of(&update.key).is_none() {
            continue;
        }
        for entry in windows_by_key.get(&update.key).into_iter().flatten() {
            let edited_by_viewer = update.editors.contains(&entry.viewer);
            let slots = (update.changed.items || (!edited_by_viewer && !update.editors.is_empty())) && store.inventory(&update.key).is_some();
            let progress = update.changed.progress;
            if !slots && !progress {
                continue;
            }
            let index = *position.entry(entry.window).or_insert_with(|| {
                refreshes.push(WindowRefreshRequest {
                    viewer: entry.viewer,
                    window: entry.window,
                    slots: false,
                    progress: false,
                });
                refreshes.len() - 1
            });
            let refresh = &mut refreshes[index];
            refresh.slots |= slots;
            refresh.progress |= progress;
        }
    }
    refreshes
}

pub fn relay_block_window_updates(
    mut updates: MessageReader<BlockEntityUpdated>,
    store: bevy_ecs::prelude::Res<ActiveBlockEntities>,
    windows: Query<(Entity, &WindowOf, &BlockWindow, Option<&PairedWith>)>,
    mut refreshes: MessageWriter<WindowRefreshRequest>,
) {
    let updates: Vec<BlockEntityUpdated> = updates.read().cloned().collect();
    if updates.is_empty() {
        return;
    }
    let watched: Vec<WatchedWindow> = windows
        .iter()
        .map(|(window, viewer, block, paired)| WatchedWindow {
            window,
            viewer: viewer.0,
            keys: std::iter::once(block.0).chain(paired.map(|paired| paired.0)).collect(),
        })
        .collect();
    for refresh in relay_refreshes(&updates, &store, &watched) {
        refreshes.write(refresh);
    }
}

pub fn pin_open_windows(mut store: ResMut<ActiveBlockEntities>, windows: Query<(&BlockWindow, Option<&PairedWith>)>) {
    store.replace_pins(windows.iter().flat_map(|(block, paired)| std::iter::once(block.0).chain(paired.map(|paired| paired.0))));
}
