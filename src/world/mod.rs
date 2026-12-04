use crate::schedule::{BlockStage, Blocks, DimensionStage, Dimensions, Finish, FinishStage, PlayerStage, Players};
use crate::server_auth::block;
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
        app.register_required_components::<crate::player::Player, crate::server_auth::block::BlockBreaking>();
        app.init_resource::<scoreboard::Scoreboard>()
            .init_resource::<weather::WeatherRng>()
            .add_message::<block::BlockActionMessage>()
            .add_message::<block::BlockEffectMessage>()
            .add_message::<block::BlockEditRejected>()
            .add_message::<block::BlockDestroyedMessage>()
            .add_message::<interaction::BlockUseMessage>()
            .add_message::<chunks::ViewChangedMessage>()
            .add_message::<chunks::DimensionSwitchMessage>()
            .add_message::<block::BlockBreakMessage>()
            .add_message::<block::BlockPlaceMessage>()
            .add_message::<presentation::PlaySoundMessage>()
            .add_message::<presentation::ParticleMessage>()
            .configure_sets(
                Dimensions,
                (
                    chunks::ChunkStage::Order,
                    chunks::ChunkStage::Notify,
                    chunks::ChunkStage::Request,
                    chunks::ChunkStage::Unload,
                    chunks::ChunkStage::Respond,
                )
                    .chain()
                    .in_set(DimensionStage::Stream),
            )
            .configure_sets(
                Players,
                (block::BlockEditStage::Review, block::BlockEditStage::Apply, block::BlockEditStage::Done)
                    .chain()
                    .in_set(PlayerStage::Edit),
            )
            .init_resource::<tick_area::TickingChunks>()
            .add_systems(
                Blocks,
                (
                    (
                        tick_area::update_tick_areas.in_set(tick_area::TickingChunkSystems),
                        tick_area::update_ticking_chunks.in_set(tick_area::TickingChunkSystems),
                        tick_area::apply_light_changes,
                    )
                        .chain()
                        .in_set(BlockStage::Load),
                    behavior::run_scheduled_ticks.in_set(BlockStage::Tick).in_set(behavior::BlockTickSystems),
                    crate::actor::ticking::update_ticking.in_set(BlockStage::Flag),
                ),
            )
            .add_systems(
                Dimensions,
                (
                    (time::advance_world_time, weather::advance_weather, crate::vanilla::block::broadcast_block_updates)
                        .chain()
                        .in_set(DimensionStage::World),
                    chunks::update_chunk_order.in_set(chunks::ChunkStage::Order),
                    chunks::request_view_chunks.in_set(chunks::ChunkStage::Request),
                    chunks::unload_distant_chunks.in_set(chunks::ChunkStage::Unload),
                ),
            )
            .add_systems(
                Players,
                (
                    (block::handle_block_actions, block::consume_placed_items).chain().in_set(block::BlockEditStage::Apply),
                    (block::wear_tools_on_break, block::update_block_breaking, crate::vanilla::block::resync_rejected_edits)
                        .chain()
                        .in_set(block::BlockEditStage::Done),
                ),
            )
            .add_systems(
                Finish,
                (
                    crate::vanilla::block::translate_block_effects,
                    crate::vanilla::block::broadcast_level_events,
                    crate::vanilla::block::broadcast_level_sounds,
                )
                    .chain()
                    .in_set(FinishStage::Send),
            );
    }
}
