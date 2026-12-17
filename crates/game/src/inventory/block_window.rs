use crate::block::BlockId;
use crate::block::component::window_component::{WindowComponent, WindowKind};
use crate::entity::components::transform::Transform;
use crate::inventory::Inventory;
use crate::inventory::container::{BlockContainerChanged, Container};
use crate::inventory::window::{Window, WindowOf, WindowRefreshRequest, open_window};
use crate::level::Dimension;
use crate::level::DimensionId;
use crate::level::block_entity::{BlockEntity, BlockEntityOf, block_entity_at};
use crate::level::levels;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::world::block_entity::BlockEntityKey;
use bedrock::protocol::v662::packets::ContainerOpenPacket;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_ecs::message::{Message, MessageCursor, MessageWriter, Messages};
use bevy_ecs::prelude::{Changed, Component, Entity, Local, Query, World};
use glam::{IVec3, Vec3};

pub const CONTAINER_REACH: f32 = 8.0;

const BLOCK_CONTAINER_ACTOR: i64 = -1;

pub fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockWindow(pub BlockEntityKey);

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct WindowContainers {
    pub lead: Entity,
    pub follower: Option<Entity>,
    seen: Vec<i32>,
}

impl WindowContainers {
    pub fn new(lead: Entity, follower: Option<Entity>) -> Self {
        Self { lead, follower, seen: Vec::new() }
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(self.lead).chain(self.follower)
    }
}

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

fn stack_ids(inventory: &Inventory) -> Vec<i32> {
    (0..inventory.size()).map(|slot| inventory.stack_id(slot)).collect()
}

fn joined(world: &World, containers: &WindowContainers) -> Option<Inventory> {
    let lead = &world.get::<Container>(containers.lead)?.slots;
    match containers.follower {
        Some(follower) => Some(Inventory::joined(lead, &world.get::<Container>(follower)?.slots)),
        None => Some(lead.clone()),
    }
}

pub fn container_inventory(world: &World, window: Entity) -> Option<Inventory> {
    joined(world, world.get::<WindowContainers>(window)?)
}

pub fn open_block_container(world: &mut World, window: Entity) -> bool {
    let Some(BlockWindow(key)) = world.get::<BlockWindow>(window).copied() else {
        return false;
    };
    let Some(entity) = block_entity_at(world, key.dimension, key.position).filter(|entity| world.get::<Container>(*entity).is_some()) else {
        return false;
    };
    world.entity_mut(window).insert(WindowContainers::new(entity, None));
    refresh_seen(world, window);
    true
}

pub fn block_container_is_valid(world: &World, window: Entity) -> bool {
    let (Some(BlockWindow(key)), Some(containers)) = (world.get::<BlockWindow>(window), world.get::<WindowContainers>(window)) else {
        return false;
    };
    is_valid(world, window) && block_entity_at(world, key.dimension, key.position) == Some(containers.lead)
}

pub fn refresh_seen(world: &mut World, window: Entity) {
    let Some(seen) = container_inventory(world, window).map(|inventory| stack_ids(&inventory)) else {
        return;
    };
    if let Some(mut containers) = world.get_mut::<WindowContainers>(window) {
        containers.seen = seen;
    }
}

fn write_container(world: &mut World, entity: Entity, slots: Inventory) {
    let changed = world
        .get::<Container>(entity)
        .is_some_and(|container| container.slots.slots() != slots.slots() || stack_ids(&container.slots) != stack_ids(&slots));
    if !changed {
        return;
    }
    if let Some(mut container) = world.get_mut::<Container>(entity) {
        container.slots = slots;
    }
    let at = world.get::<BlockEntity>(entity).map(|at| at.pos);
    let dimension = world.get::<BlockEntityOf>(entity).and_then(|of| world.get::<Dimension>(of.0)).map(Dimension::id);
    if let (Some(position), Some(dimension_id)) = (at, dimension) {
        world.write_message(BlockContainerChanged { dimension_id, position });
    }
}

pub fn commit_containers(world: &mut World, window: Entity, edited: Inventory) {
    let Some(containers) = world.get::<WindowContainers>(window).cloned() else {
        return;
    };
    match containers.follower {
        Some(follower) => {
            let lead_size = world.get::<Container>(containers.lead).map_or(0, |container| container.slots.size());
            let follower_size = world.get::<Container>(follower).map_or(0, |container| container.slots.size());
            write_container(world, containers.lead, edited.segment(0, lead_size));
            write_container(world, follower, edited.segment(lead_size, follower_size));
        }
        None => write_container(world, containers.lead, edited),
    }
    refresh_seen(world, window);
}

pub fn refresh_container_windows(mut windows: Query<(Entity, &WindowOf, &mut WindowContainers)>, containers: Query<&Container>, mut refreshes: MessageWriter<WindowRefreshRequest>) {
    for (window, viewer, mut watched) in &mut windows {
        let current: Vec<i32> = watched
            .entities()
            .filter_map(|entity| containers.get(entity).ok())
            .flat_map(|container| stack_ids(&container.slots))
            .collect();
        if current != watched.seen {
            watched.seen = current;
            refreshes.write(WindowRefreshRequest {
                viewer: viewer.0,
                window,
                slots: true,
                progress: false,
            });
        }
    }
}

pub fn refresh_progress<C: Component>(windows: Query<(Entity, &WindowOf, &WindowContainers)>, changed: Query<(), Changed<C>>, mut refreshes: MessageWriter<WindowRefreshRequest>) {
    for (window, viewer, containers) in &windows {
        if changed.contains(containers.lead) {
            refreshes.write(WindowRefreshRequest {
                viewer: viewer.0,
                window,
                slots: false,
                progress: true,
            });
        }
    }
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
