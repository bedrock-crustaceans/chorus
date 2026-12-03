use crate::schedule::GameSet;
use crate::server_auth::block;
use crate::{Tick, TickSet};
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod announce;
pub mod bed;
pub mod behavior;
pub mod block_entity;
pub mod bucket;
pub mod chunks;
pub mod container;
pub mod fluid;
pub mod furnace;
pub mod interaction;
pub mod jukebox;
pub mod presentation;
pub mod scoreboard;
pub mod structure;
pub mod tick_area;
pub mod time;
pub mod tnt;
pub mod weather;
pub mod window;
pub mod workbench;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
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
            tnt::TntPlugin,
            jukebox::JukeboxPlugin,
            structure::StructurePlugin,
        ))
        .init_resource::<scoreboard::Scoreboard>()
        .add_message::<block::BlockActionMessage>()
        .add_message::<block::BlockEffectMessage>()
        .add_message::<block::BlockEditRejected>()
        .add_message::<block::BlockDestroyedMessage>()
        .add_message::<interaction::BlockUseMessage>()
        .add_message::<chunks::ViewChangedMessage>()
        .add_message::<chunks::DimensionSwitchMessage>()
        .configure_sets(
            Tick,
            (
                chunks::ChunkSet::Decode,
                chunks::ChunkSet::Order,
                chunks::ChunkSet::Notify,
                chunks::ChunkSet::Request,
                chunks::ChunkSet::Unload,
                chunks::ChunkSet::Respond,
            )
                .chain()
                .in_set(GameSet::Chunks),
        )
        .init_resource::<tick_area::TickingChunks>()
        .add_systems(
            Tick,
            (
                tick_area::update_tick_areas,
                tick_area::update_ticking_chunks,
                tick_area::apply_light_changes,
                behavior::run_scheduled_ticks,
                crate::actor::ticking::update_ticking,
            )
                .chain()
                .in_set(GameSet::Ticks),
        )
        .add_systems(
            Tick,
            (
                (time::advance_world_time, weather::advance_weather).chain().in_set(GameSet::World),
                (block::handle_block_actions, block::consume_placed_items, block::wear_tools_on_break, block::update_block_breaking)
                    .chain()
                    .in_set(GameSet::World),
                chunks::update_chunk_order.in_set(chunks::ChunkSet::Order),
                chunks::request_view_chunks.in_set(chunks::ChunkSet::Request),
                chunks::unload_distant_chunks.in_set(chunks::ChunkSet::Unload),
            ),
        )
        .add_systems(
            Tick,
            (
                crate::vanilla::block::resync_rejected_edits,
                crate::vanilla::block::broadcast_block_updates,
                crate::vanilla::block::translate_block_effects,
                crate::vanilla::block::broadcast_level_events,
                crate::vanilla::block::broadcast_level_sounds,
            )
                .chain()
                .in_set(TickSet::Last),
        );
    }
}
