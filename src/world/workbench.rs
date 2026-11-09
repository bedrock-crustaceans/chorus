use crate::Tick;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::network::BedrockProtocol;
use crate::network::handler::inventory::{InventoryMessage, send_content, send_grid};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::player::inventory::PlayerInventory;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::world::container::{OpenContainer, within_reach};
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::ContainerOpenPacket;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2225::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res};
use glam::IVec3;

pub const WORKBENCH_WINDOW: ContainerID = ContainerID(3);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenWorkbench {
    pub window: ContainerID,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenWorkbenchRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

pub fn is_workbench(blocks: &BlockRegistry, block_id: i32) -> bool {
    blocks
        .get_permutation(block_id)
        .is_some_and(|permutation| permutation.get_identifier() == crate::block::block_id::CRAFTING_TABLE)
}

fn workbench_at(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> bool {
    level.get_block(dimension, position.x, position.y, position.z, 0).is_some_and(|block| is_workbench(blocks, block))
}

/// Empties the crafting grid back into the inventory and returns what did not fit.
pub fn return_crafting_grid(inventory: &mut PlayerInventory, items: &ItemRegistry) -> Vec<ItemStack> {
    let mut leftovers = Vec::new();
    for stack in inventory.craft_mut().take_all() {
        if !inventory.main_mut().add(stack.clone(), items.max_stack_size(stack.id)) {
            leftovers.push(stack);
        }
    }

    leftovers
}

pub fn settle_grid(entity: Entity, session: &mut Session, inventory: &mut PlayerInventory, items: &ItemRegistry, workbench: bool, dropped: &mut MessageWriter<InventoryMessage>) {
    if inventory.craft().slots().iter().all(ItemStack::is_empty) {
        return;
    }

    for stack in return_crafting_grid(inventory, items) {
        dropped.write(InventoryMessage::Dropped { entity, stack, randomly: false });
    }
    send_content(session, inventory, ContainerID::INVENTORY);
    send_grid(session, inventory, workbench);
}

type Opening = (
    Entity,
    &'static mut Session,
    &'static Transform,
    &'static ChunkView,
    &'static ActorId,
    Has<Dead>,
    Has<OpenContainer>,
    Option<&'static OpenWorkbench>,
);

#[allow(clippy::too_many_arguments)]
pub fn open_workbenches(
    mut requests: MessageReader<OpenWorkbenchRequest>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    mut players: Query<Opening>,
    mut commands: Commands,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for request in requests.read() {
        let Ok((entity, mut session, transform, view, actor, dead, chest_open, current)) = players.get_mut(request.entity) else {
            continue;
        };
        let (dimension, position) = (request.dimension, request.position);
        let valid = !dead
            && !chest_open
            && current.is_none()
            && session.get_state() == SessionState::Play
            && view.dimension == dimension
            && within_reach(transform, position)
            && workbench_at(&level, &blocks, dimension, position);
        if !valid {
            continue;
        }

        let open = OpenWorkbench {
            window: WORKBENCH_WINDOW,
            dimension,
            position,
        };
        session.send(BedrockProtocol::ContainerOpenPacket(
            ContainerOpenPacket {
                container_id: open.window,
                container_type: ContainerType::Workbench,
                position: NetworkBlockPosition {
                    x: position.x,
                    y: position.y,
                    z: position.z,
                },
                target_actor_id: ActorUniqueID(actor.unique_id),
            }
            .into(),
        ));
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type WorkbenchViewer = (
    Entity,
    &'static mut Session,
    &'static mut PlayerInventory,
    &'static Transform,
    &'static ChunkView,
    Has<Dead>,
    &'static OpenWorkbench,
);

#[allow(clippy::too_many_arguments)]
pub fn close_unreachable_workbenches(
    mut players: Query<WorkbenchViewer>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut commands: Commands,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for (entity, mut session, mut inventory, transform, view, dead, open) in &mut players {
        let reachable = !dead && view.dimension == open.dimension && within_reach(transform, open.position) && workbench_at(&level, &blocks, open.dimension, open.position);
        if reachable {
            continue;
        }

        session.send(BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id: open.window,
                container_type: ContainerType::Workbench,
                server_initiated_close: true,
            }
            .into(),
        ));
        commands.entity(entity).remove::<OpenWorkbench>();
        settle_grid(entity, &mut session, &mut inventory, &items, true, &mut inventory_writer);
        inventory_writer.write(InventoryMessage::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub struct WorkbenchPlugin;

impl Plugin for WorkbenchPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OpenWorkbenchRequest>()
            .add_systems(Tick, (close_unreachable_workbenches, open_workbenches).chain().in_set(GameSet::Actors));
    }
}
