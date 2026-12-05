use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::inventory::window::{CraftingGridChanged, WindowForceClosed, WindowStage, WindowTarget};
use crate::inventory::window::{OpenWindow, within_reach};
use crate::inventory::{InventoryActivity, InventoryChanged};
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::Players;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, IntoScheduleConfigs, Query, Res};
use glam::IVec3;

pub use chorus_game::world::workbench::*;

fn workbench_at(level: &Level, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    level.get_block(dimension, position.into(), 0).is_some_and(|block| is_workbench(blocks, block))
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
    mut inventory_writer: MessageWriter<InventoryActivity>,
    mut opened: MessageWriter<WorkbenchOpened>,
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
            && view.dimension() == dimension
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
        opened.write(WorkbenchOpened { entity, open });
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryActivity::Opened {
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
    mut inventory_writer: MessageWriter<InventoryActivity>,
    mut forced: MessageWriter<WindowForceClosed>,
    mut changed: MessageWriter<InventoryChanged>,
    mut grid: MessageWriter<CraftingGridChanged>,
) {
    for (entity, mut inventory, transform, view, dead, open) in &mut players {
        let reachable = !dead && view.dimension() == open.dimension && within_reach(transform, open.position) && workbench_at(&level, &blocks, open.dimension, open.position);
        if reachable {
            continue;
        }

        forced.write(WindowForceClosed {
            entity,
            target: WindowTarget::Workbench(*open),
        });
        commands.entity(entity).remove::<OpenWorkbench>();
        if settle_grid(entity, &mut inventory, &items, &mut inventory_writer) {
            changed.write(InventoryChanged { entity });
            grid.write(CraftingGridChanged { entity, workbench: true });
        }
        inventory_writer.write(InventoryActivity::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub struct WorkbenchPlugin;

impl Plugin for WorkbenchPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OpenWorkbenchRequest>()
            .add_message::<WorkbenchOpened>()
            .add_systems(Players, (close_unreachable_workbenches, open_workbenches).chain().in_set(WindowStage::Update));
    }
}
