use crate::block::component::crafting_table_component::CraftingTableComponent;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::Players;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::inventory::{InventoryChangedMessage, InventoryMessage};
use crate::world::window::{CraftingGridChangedMessage, WindowForceClosedMessage, WindowStage, WindowTarget};
use crate::world::window::{OpenWindow, within_reach};
use bedrock::protocol::v662::enums::ContainerID;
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
pub struct WorkbenchOpenedMessage {
    pub entity: Entity,
    pub open: OpenWorkbench,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenWorkbenchRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

pub fn is_workbench(blocks: &BlockRegistry, block_id: i32) -> bool {
    blocks.component::<CraftingTableComponent>(block_id).is_some()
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

pub fn settle_grid(entity: Entity, inventory: &mut PlayerInventory, items: &ItemRegistry, dropped: &mut MessageWriter<InventoryMessage>) -> bool {
    if inventory.craft().slots().iter().all(ItemStack::is_empty) {
        return false;
    }

    for stack in return_crafting_grid(inventory, items) {
        dropped.write(InventoryMessage::Dropped { entity, stack, randomly: false });
    }
    true
}

type Opening = (
    Entity,
    &'static Session,
    &'static Transform,
    &'static ChunkView,
    Has<Dead>,
    Has<OpenWindow>,
    Option<&'static OpenWorkbench>,
);

pub fn open_workbenches(
    mut requests: MessageReader<OpenWorkbenchRequest>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    mut players: Query<Opening>,
    mut commands: Commands,
    mut inventory_writer: MessageWriter<InventoryMessage>,
    mut opened: MessageWriter<WorkbenchOpenedMessage>,
) {
    for request in requests.read() {
        let Ok((entity, session, transform, view, dead, window_open, current)) = players.get_mut(request.entity) else {
            continue;
        };
        let (dimension, position) = (request.dimension, request.position);
        let valid = !dead
            && !window_open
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
        opened.write(WorkbenchOpenedMessage { entity, open });
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type WorkbenchViewer = (Entity, &'static mut PlayerInventory, &'static Transform, &'static ChunkView, Has<Dead>, &'static OpenWorkbench);

pub fn close_unreachable_workbenches(
    mut players: Query<WorkbenchViewer>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut commands: Commands,
    mut inventory_writer: MessageWriter<InventoryMessage>,
    mut forced: MessageWriter<WindowForceClosedMessage>,
    mut changed: MessageWriter<InventoryChangedMessage>,
    mut grid: MessageWriter<CraftingGridChangedMessage>,
) {
    for (entity, mut inventory, transform, view, dead, open) in &mut players {
        let reachable = !dead && view.dimension == open.dimension && within_reach(transform, open.position) && workbench_at(&level, &blocks, open.dimension, open.position);
        if reachable {
            continue;
        }

        forced.write(WindowForceClosedMessage {
            entity,
            target: WindowTarget::Workbench(*open),
        });
        commands.entity(entity).remove::<OpenWorkbench>();
        if settle_grid(entity, &mut inventory, &items, &mut inventory_writer) {
            changed.write(InventoryChangedMessage { entity });
            grid.write(CraftingGridChangedMessage { entity, workbench: true });
        }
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
            .add_message::<WorkbenchOpenedMessage>()
            .add_systems(Players, (close_unreachable_workbenches, open_workbenches).chain().in_set(WindowStage::Update));
    }
}
