use crate::schedule::GameSet;
use crate::{Priority, Scheduler, Tick, TickSet};
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod announce;
pub mod bed;
pub mod behavior;
pub mod blob_cache;
pub mod block;
pub mod block_entity;
pub mod bucket;
pub mod chunks;
pub mod container;
pub mod fluid;
pub mod furnace;
pub mod interaction;
pub mod tick_area;
pub mod time;
pub mod weather;
pub mod window;
pub mod workbench;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        Scheduler::register::<chunks::ChunkSendTask, _>(app.world_mut(), Priority::Io, chunks::transmit_pending_chunks);
        app.add_plugins((
            behavior::BlockBehaviorPlugin,
            block_entity::BlockEntityPlugin,
            container::ContainerPlugin,
            bed::BedPlugin,
            bucket::BucketPlugin,
            fluid::FluidPlugin,
            workbench::WorkbenchPlugin,
            window::WindowPlugin,
            furnace::FurnacePlugin,
        ))
        .add_message::<block::BlockActionMessage>()
        .add_message::<block::BlockEditRejected>()
        .add_message::<block::BlockDestroyedMessage>()
        .add_message::<interaction::BlockUseMessage>()
        .init_resource::<chunks::ChunkSerializer>()
        .add_systems(Tick, (tick_area::update_tick_areas, behavior::run_scheduled_ticks).chain().in_set(GameSet::Ticks))
        .add_systems(
            Tick,
            (
                blob_cache::handle_cache_status.in_set(GameSet::Connection),
                (time::advance_world_time, weather::advance_weather).chain().in_set(GameSet::World),
                (block::handle_block_actions, block::consume_placed_items, block::wear_tools_on_break, block::update_block_breaking)
                    .chain()
                    .in_set(GameSet::World),
                (
                    blob_cache::handle_blob_status,
                    chunks::update_chunk_order,
                    chunks::request_view_chunks,
                    chunks::unload_distant_chunks,
                    chunks::handle_sub_chunk_request,
                )
                    .chain()
                    .in_set(GameSet::Chunks),
            ),
        )
        .add_systems(
            Tick,
            (
                block::resync_rejected_edits,
                block::broadcast_block_updates,
                block::broadcast_level_events,
                block::broadcast_level_sounds,
            )
                .chain()
                .in_set(TickSet::Last),
        );
    }
}
