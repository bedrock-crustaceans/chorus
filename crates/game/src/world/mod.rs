use crate::block_edit;
use crate::core::config::AppConfigExt;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::schedule::{BlockStage, Blocks, DimensionStage, Dimensions, Finish, FinishStage, PlayerStage, Players, Receive, ReceiveStage};
use crate::{Priority, Scheduler};
use bedrock::protocol::v662::packets::ClientCacheStatusPacket;
use bedrock::protocol::v712::packets::ServerBoundLoadingScreenPacket;
use bedrock::protocol::v1001::packets::ClientCacheBlobStatusPacket;
use bedrock::protocol::v1001::packets::SubChunkRequestPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoSystem;
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod announce;
pub mod bed;
pub mod behavior;
pub mod block_entity;
pub mod blocks;
pub mod chunks;
pub mod dimensions;
pub mod door;
pub mod explosion;
pub mod fluid;
pub mod grass;
pub mod hanging_sign;
pub mod instances;
pub mod jukebox;
pub mod lectern;
pub mod locator;
pub mod presentation;
pub mod scoreboard;
pub mod strike;
#[cfg(test)]
pub(crate) mod test_levels;
pub mod tick_area;
#[cfg(test)]
mod tick_tests;
pub mod time;
pub mod tnt;
pub mod weather;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, crate::block_edit::BlockBreaking>();
        app.init_config::<block_edit::limits::BreakLimitsConfig>();
        Scheduler::register::<chunks::ChunkSendTask, _>(app.world_mut(), Priority::Io, chunks::net::transmit_pending_chunks);
        app.add_message::<crate::player::wear::ItemWearRequest>()
            .route_packet::<ClientCacheStatusPacket>()
            .route_packet::<ServerBoundLoadingScreenPacket>()
            .route_packet::<ClientCacheBlobStatusPacket>()
            .route_packet::<SubChunkRequestPacket<BedrockProtocol>>()
            .insert_resource(chunks::ChunkPipeline::new(chunks::net::build_payload))
            .add_observer(chunks::net::track_world_state)
            .add_observer(block_edit::orientation::orient_placement)
            .add_systems(Receive, chunks::blob_cache::handle_cache_status.in_set(ReceiveStage::Connect))
            .add_systems(Receive, chunks::blob_cache::handle_blob_status.in_set(ReceiveStage::Decode))
            .add_systems(Receive, chunks::net::handle_loading_screens.in_set(ReceiveStage::Decode))
            .add_systems(
                Dimensions,
                (chunks::net::send_dimension_switches, chunks::net::send_view_updates).chain().in_set(chunks::ChunkStage::Notify),
            )
            .add_systems(Dimensions, chunks::net::handle_sub_chunk_request.in_set(chunks::ChunkStage::Respond));
        app.init_resource::<scoreboard::Scoreboard>()
            .init_resource::<instances::WorldInstances>()
            .init_resource::<crate::level::OpenStorages>()
            .init_resource::<dimensions::DimensionRegistry>()
            .init_resource::<weather::WeatherRng>()
            .add_message::<block_edit::BlockActionRequest>()
            .add_message::<block_edit::BlockEffectRequest>()
            .add_message::<block_edit::BlockEditRejected>()
            .add_message::<block_edit::BlockDestroyed>()
            .add_message::<block_edit::block_use::BlockUsed>()
            .add_message::<strike::BlockStruck>()
            .add_message::<chunks::ViewChanged>()
            .add_message::<chunks::DimensionSwitched>()
            .add_message::<block_edit::BlockBroken>()
            .add_message::<block_edit::BlockBreakStarted>()
            .add_message::<block_edit::BlockBreakAborted>()
            .add_message::<block_edit::BlockPlaced>()
            .add_message::<presentation::PlaySoundRequest>()
            .add_message::<presentation::ParticleRequest>()
            .add_message::<presentation::TitleRequest>()
            .add_message::<presentation::ToastRequest>()
            .add_message::<presentation::HudRequest>()
            .add_message::<presentation::LevelEventDataRequest>()
            .add_message::<explosion::ExplosionRequest>()
            .add_message::<explosion::Exploded>()
            .init_resource::<explosion::ExplosionQueue>()
            .init_resource::<explosion::ExplosionRules>()
            .init_resource::<crate::actor::ai::AiRng>()
            .add_systems(
                crate::schedule::Actors,
                (
                    explosion::gather_explosion_resistances,
                    explosion::reach_of_explosions.pipe(crate::actor::targeting::ask_targets),
                    explosion::plan_explosions,
                    explosion::review_explosions,
                    explosion::apply_explosions,
                    crate::level::block_entity::reconcile_block_entities,
                )
                    .chain()
                    .in_set(crate::player::health::DamageStage::Request),
            )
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
                Finish,
                (
                    crate::level::block_entity::BlockEntitySystems::Reconcile,
                    crate::level::block_entity::BlockEntitySystems::Track,
                    crate::level::block_entity::BlockEntitySystems::Refresh,
                )
                    .in_set(FinishStage::Cleanup),
            )
            .configure_sets(
                Players,
                (block_edit::BlockEditStage::Review, block_edit::BlockEditStage::Apply, block_edit::BlockEditStage::Done)
                    .chain()
                    .in_set(PlayerStage::Edit),
            )
            .init_resource::<tick_area::TickingChunks>()
            .add_systems(
                Blocks,
                (
                    (
                        crate::level::block_entity::track_block_entity_chunks,
                        crate::level::block_entity::reconcile_block_entities,
                        tick_area::update_tick_areas.in_set(tick_area::TickingChunkSystems),
                        tick_area::update_ticking_chunks.in_set(tick_area::TickingChunkSystems),
                        tick_area::apply_light_changes,
                    )
                        .chain()
                        .in_set(BlockStage::Load),
                    chunks::loader::mark_loaded_loaders.in_set(BlockStage::Spawn),
                    behavior::run_block_ticks.in_set(BlockStage::Tick).in_set(behavior::BlockTickSystems),
                    crate::actor::ticking::update_ticking.in_set(BlockStage::Flag),
                ),
            )
            .add_systems(
                Dimensions,
                (
                    (time::advance_world_time, weather::advance_weather, crate::block_edit::net::broadcast_block_updates)
                        .chain()
                        .in_set(DimensionStage::World),
                    chunks::update_chunk_order.in_set(chunks::ChunkStage::Order),
                    (chunks::loader::request_loader_chunks, chunks::queue_chunk_sends).chain().in_set(chunks::ChunkStage::Request),
                    (chunks::unload_distant_chunks, crate::level::block_entity::track_block_entity_chunks)
                        .chain()
                        .in_set(chunks::ChunkStage::Unload),
                ),
            )
            .add_systems(
                Players,
                (
                    block_edit::review_block_actions
                        .run_if(bevy_ecs::schedule::common_conditions::on_message::<block_edit::BlockActionRequest>)
                        .in_set(block_edit::BlockEditStage::Review),
                    (block_edit::handle_block_actions, block_edit::consume_placed_items).chain().in_set(block_edit::BlockEditStage::Apply),
                    crate::level::block_entity::reconcile_block_entities
                        .after(block_edit::BlockEditStage::Apply)
                        .before(block_edit::BlockEditStage::Done),
                    (block_edit::wear_tools_on_break, block_edit::update_block_breaking, crate::block_edit::net::resync_rejected_edits)
                        .chain()
                        .in_set(block_edit::BlockEditStage::Done),
                ),
            )
            .add_systems(Dimensions, (announce::broadcast_rule_changes, announce::resend_level_state).in_set(DimensionStage::World))
            .add_systems(
                Finish,
                (
                    presentation::sync::send_sounds,
                    presentation::sync::send_particles,
                    presentation::sync::send_titles,
                    presentation::sync::send_toasts,
                    presentation::sync::send_hud,
                    presentation::sync::send_level_event_data,
                    scoreboard::sync::sync_scoreboard,
                )
                    .in_set(FinishStage::Send),
            )
            .add_systems(
                Finish,
                (
                    crate::block_edit::net::translate_block_effects,
                    crate::block_edit::net::broadcast_level_events,
                    crate::block_edit::net::broadcast_level_sounds,
                )
                    .chain()
                    .in_set(FinishStage::Send),
            );
    }
}
