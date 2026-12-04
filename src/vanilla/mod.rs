pub mod actor;
pub mod actor_movement;
pub mod bed;
pub mod blob_cache;
pub mod block;
pub mod brush;
pub mod camera;
pub mod chat;
pub mod chunks;
pub mod commands;
pub mod crossbow;
pub mod effect;
pub mod firework;
pub mod fishing;
pub mod gamemode;
pub mod health;
pub mod hud;
pub mod hunger;
pub mod input_lock;
pub mod interaction;
pub mod inventory;
pub mod item_use;
pub mod loot;
pub mod melee;
pub mod movement;
pub mod player;
pub mod potion;
pub mod presentation;
pub mod projectile;
pub mod properties;
pub mod riding;
pub mod scoreboard;
pub mod shield;
pub mod skin;
pub mod transfer;
pub mod window;

use crate::chat::{AnnouncementSystems, ChatStage};
use crate::command::dispatch::CommandStage;
use crate::player::health::{DamageStage, HealthSystems};
use crate::registry::command_registry::CommandRegistry;
use crate::schedule::{ActorStage, Actors, DimensionStage, Dimensions, Finish, FinishStage, PlayerStage, Players, Receive, ReceiveStage, ReplicateStage, SyncSystems};
use crate::server_auth::inventory::InventoryStage;
use crate::server_auth::movement::{MovementStage, movement_enabled};
use crate::world::chunks::{ChunkPipeline, ChunkSendTask, ChunkStage};
use crate::{Priority, Scheduler};
use bevy_app::{App, Plugin, Startup};
use bevy_ecs::prelude::ResMut;
use bevy_ecs::schedule::IntoScheduleConfigs;

pub struct VanillaProtocolPlugin;

impl Plugin for VanillaProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, crate::player::SyncedEquipment>();
        app.register_required_components::<crate::player::Player, crate::player::SyncedVisibleEffects>();
        Scheduler::register::<ChunkSendTask, _>(app.world_mut(), Priority::Io, chunks::transmit_pending_chunks);
        app.insert_resource(projectile::vanilla_projectiles());
        app.insert_resource(health::magic_enchantments());
        app.insert_resource(melee::vanilla_melee_enchantments());
        app.insert_resource(melee::vanilla_fire_rules());
        app.insert_resource(shield::vanilla_shield_rules());
        app.insert_resource(brush::vanilla_brush_rules());
        app.insert_resource(potion::vanilla_potions());
        app.insert_resource(loot::vanilla_loot_tables());
        app.init_resource::<inventory::InventoryReplies>()
            .insert_resource(ChunkPipeline::new(chunks::build_payload))
            .add_observer(chunks::track_world_state)
            .add_message::<skin::PlayerSkinChangedMessage>()
            .add_message::<actor::EchoedActorEventMessage>()
            .add_systems(Startup, register_commands.after(CommandRegistry::init))
            .add_systems(Startup, item_use::register_use_rules.after(crate::registry::item_registry::ItemRegistry::init))
            .add_systems(Startup, shield::register_shield_items.after(crate::registry::item_registry::ItemRegistry::init))
            .add_systems(Startup, melee::register_smash_items.after(crate::registry::item_registry::ItemRegistry::init))
            .add_systems(Startup, brush::register_brush_items.after(crate::registry::item_registry::ItemRegistry::init))
            .add_systems(Startup, crossbow::register_chargers.after(crate::registry::item_registry::ItemRegistry::init))
            .add_systems(Receive, (blob_cache::handle_cache_status, skin::handle_skin_changes).in_set(ReceiveStage::Connect))
            .add_systems(
                Receive,
                (
                    movement::decode_player_input.in_set(MovementStage::Decode),
                    movement::decode_client_report.in_set(MovementStage::Decode).run_if(movement_enabled),
                    inventory::decode_inventory_requests,
                    blob_cache::handle_blob_status,
                    item_use::decode_item_use,
                    item_use::decode_item_use_on_block,
                    shield::decode_swings,
                    actor::decode_reported_actor_events,
                    riding::decode_stop_riding,
                    interaction::decode_attack_requests,
                )
                    .in_set(ReceiveStage::Decode),
            )
            .add_systems(Dimensions, crate::world::announce::broadcast_rule_changes.in_set(DimensionStage::World))
            .add_systems(Dimensions, (chunks::send_dimension_switches, chunks::send_view_updates).chain().in_set(ChunkStage::Notify))
            .add_systems(Dimensions, chunks::handle_sub_chunk_request.in_set(ChunkStage::Respond))
            .add_systems(Dimensions, (actor::send_actor_removed, actor::send_actor_hidden).chain().in_set(ReplicateStage::Despawn))
            .add_systems(
                Dimensions,
                (
                    actor::send_player_spawns,
                    actor::send_actor_spawns,
                    projectile::send_projectile_spawns,
                    firework::send_rocket_spawns,
                    potion::send_cloud_spawns,
                    (actor::send_player_lists_on_join, actor::send_player_lists_on_quit).chain(),
                )
                    .chain()
                    .in_set(ReplicateStage::Spawn),
            )
            .add_systems(Players, commands::send_soft_enum_updates.after(CommandStage::Done).in_set(PlayerStage::Request))
            .add_systems(Players, (chat::broadcast_chat, chat::send_player_text, chat::send_player_translated).in_set(ChatStage::Done))
            .add_systems(Players, chat::broadcast_message.in_set(ChatStage::Done).after(AnnouncementSystems))
            .add_systems(Players, inventory::send_inventory_results.in_set(InventoryStage::Encode))
            .add_systems(
                Players,
                (bed::send_spawn_point_changes, bed::send_sleep_state).after(crate::world::bed::SleepSystems).in_set(PlayerStage::Act),
            )
            .add_systems(
                Players,
                (
                    window::send_window_refreshes,
                    window::send_forced_closes,
                    window::send_window_opened,
                    window::send_workbench_opened,
                    window::send_grid_changes,
                )
                    .chain()
                    .in_set(crate::world::window::WindowStage::Notify),
            )
            .add_systems(
                Players,
                (gamemode::sync_gamemode, gamemode::sync_fly_speed, input_lock::sync_input_locks)
                    .after(CommandStage::Done)
                    .in_set(PlayerStage::Act),
            )
            .add_systems(Players, movement::apply_equipment.before(MovementStage::Simulate).in_set(PlayerStage::Move))
            .add_systems(
                Players,
                ((movement::send_corrections, movement::send_resyncs).run_if(movement_enabled), movement::send_movement_kicks).in_set(MovementStage::Encode),
            )
            .add_systems(
                Actors,
                (
                    health::send_damage_events.in_set(DamageStage::Done).before(HealthSystems::Death),
                    health::send_health_changes.in_set(DamageStage::Resolve),
                    health::send_attack_effects.in_set(DamageStage::Resolve),
                    health::send_player_vanishes.in_set(DamageStage::Done).after(HealthSystems::Vanish),
                    health::send_respawns.in_set(DamageStage::Apply).after(HealthSystems::Respawn),
                    health::send_respawn_points.in_set(DamageStage::Apply).after(HealthSystems::RespawnPoints),
                    health::send_death_info.in_set(DamageStage::Done).after(HealthSystems::Announce),
                    hunger::sync_hunger.in_set(DamageStage::Done),
                ),
            )
            .add_systems(
                Actors,
                (
                    actor_movement::broadcast_movement,
                    (
                        actor::broadcast_gamemode_changes,
                        actor::broadcast_property_changes,
                        actor::broadcast_player_flags,
                        actor::broadcast_equipment,
                        actor::broadcast_swings,
                        actor::send_actor_swings,
                        actor::send_burning_changes,
                        actor::send_orb_value_changes,
                        fishing::send_hook_events,
                        projectile::send_return_flags,
                        firework::send_rocket_bursts,
                        fishing::send_hook_data.after(fishing::send_hook_events),
                        actor::send_experience_collected,
                        actor::send_item_taken,
                        actor::send_item_stack_sizes,
                        (
                            inventory::send_changed_inventories,
                            effect::sync_effects,
                            effect::broadcast_visible_effects.after(effect::sync_effects),
                            inventory::send_worn_slots,
                            riding::send_links,
                            movement::send_forced_moves,
                            actor::send_item_consuming,
                            actor::send_echoed_actor_events,
                        ),
                    ),
                    player::send_motion,
                )
                    .chain()
                    .in_set(ActorStage::Sync)
                    .in_set(SyncSystems),
            )
            .add_systems(
                Finish,
                (
                    hunger::sync_experience,
                    window::send_block_events,
                    window::send_block_entity_data,
                    crossbow::send_charge_finished,
                    shield::send_item_cooldowns,
                    shield::send_own_shield_flags,
                    player::send_teleports,
                    player::send_form_requests,
                    presentation::send_sounds,
                    presentation::send_particles,
                    potion::send_cloud_radius,
                    scoreboard::sync_scoreboard,
                )
                    .in_set(FinishStage::Send),
            );
    }
}

fn register_commands(mut registry: ResMut<CommandRegistry>) {
    registry.register(&camera::command::CAMERA_COMMAND);
    registry.register(&transfer::TRANSFER_COMMAND);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bedrock_only_commands_are_registered_once_the_registry_exists() {
        let mut app = App::new();
        app.add_systems(Startup, CommandRegistry::init).add_systems(Startup, register_commands.after(CommandRegistry::init));
        app.update();
        let registry = app.world().resource::<CommandRegistry>();
        assert!(registry.get("camera").is_some());
        assert!(registry.get("transfer").is_some());
    }
}
