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

use crate::actor::viewers::ActorSet;
use crate::chat::ChatSet;
use crate::player::health::DamageSet;
use crate::registry::command_registry::CommandRegistry;
use crate::schedule::GameSet;
use crate::server_auth::interaction::InteractionSet;
use crate::server_auth::inventory::InventorySet;
use crate::server_auth::movement::{MovementSet, movement_enabled};
use crate::world::chunks::{ChunkPipeline, ChunkSendTask, ChunkSet};
use crate::{Priority, Scheduler, Tick};
use bevy_app::{App, Plugin, Startup};
use bevy_ecs::prelude::ResMut;
use bevy_ecs::schedule::IntoScheduleConfigs;

pub struct VanillaProtocolPlugin;

impl Plugin for VanillaProtocolPlugin {
    fn build(&self, app: &mut App) {
        Scheduler::register::<ChunkSendTask, _>(app.world_mut(), Priority::Io, chunks::transmit_pending_chunks);
        app.insert_resource(projectile::vanilla_projectiles());
        app.insert_resource(health::magic_enchantments());
        app.insert_resource(melee::vanilla_melee_enchantments());
        app.insert_resource(melee::vanilla_fire_rules());
        app.insert_resource(shield::vanilla_shield_rules());
        app.insert_resource(brush::vanilla_brush_rules());
        app.insert_resource(potion::vanilla_potions());
        app.insert_resource(loot::vanilla_loot_tables());
        app.add_systems(
            Tick,
            (
                movement::decode_player_input.in_set(MovementSet::Decode),
                movement::decode_client_report.in_set(MovementSet::Decode).run_if(movement_enabled),
            ),
        )
        .init_resource::<inventory::InventoryReplies>()
        .add_systems(Tick, inventory::decode_inventory_requests.in_set(InventorySet::Decode))
        .add_systems(Tick, inventory::send_inventory_results.in_set(InventorySet::Encode))
        .add_systems(Tick, inventory::send_changed_inventories.in_set(ActorSet::Show))
        .add_systems(Tick, (actor::send_player_lists_on_join, actor::send_player_lists_on_quit).in_set(ActorSet::Join))
        .add_systems(
            Tick,
            (
                actor::send_actor_hidden,
                actor::send_player_spawns,
                actor::send_actor_spawns.after(crate::actor::kind::sync_summon_enum),
                projectile::send_projectile_spawns,
                firework::send_rocket_spawns,
                potion::send_cloud_spawns,
                actor::send_item_taken,
                actor::send_item_stack_sizes,
            )
                .in_set(ActorSet::Show),
        )
        .add_systems(
            Tick,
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
            )
                .in_set(ActorSet::Notify),
        )
        .add_systems(
            Tick,
            (
                health::send_damage_events.in_set(DamageSet::Done).before(crate::actor::orb::mark_experience_owed),
                health::send_health_changes.in_set(DamageSet::Resolve),
                health::send_attack_effects.in_set(DamageSet::Resolve),
                health::send_player_vanishes.in_set(DamageSet::Done).after(crate::player::health::vanish_dead_players),
                health::send_respawns.in_set(DamageSet::Apply).after(crate::player::health::handle_respawn),
                health::send_death_info.in_set(DamageSet::Done).after(crate::player::health::announce_death),
                hunger::sync_hunger.in_set(DamageSet::Done),
                hunger::sync_experience.in_set(GameSet::Chat),
                effect::sync_effects.in_set(GameSet::Broadcast),
                effect::broadcast_visible_effects.in_set(GameSet::Broadcast).after(effect::sync_effects),
                inventory::send_worn_slots.in_set(GameSet::Broadcast).after(crate::player::wear::apply_item_wear),
            ),
        )
        .add_systems(Tick, (bed::send_spawn_point_changes, bed::send_sleep_state).in_set(crate::world::bed::BedSet::Notify))
        .add_systems(
            Tick,
            (
                window::send_window_refreshes,
                window::send_forced_closes,
                window::send_window_opened,
                window::send_workbench_opened,
                window::send_grid_changes,
            )
                .chain()
                .in_set(crate::world::window::WindowSet::Notify),
        )
        .add_systems(Tick, (window::send_block_events, window::send_block_entity_data).in_set(GameSet::Broadcast))
        .add_systems(Tick, actor_movement::broadcast_movement.in_set(ActorSet::Move))
        .add_systems(Tick, actor::send_actor_removed.in_set(ActorSet::Remove))
        .add_systems(Tick, (chat::broadcast_chat, chat::send_player_text, chat::send_player_translated).in_set(ChatSet::Done))
        .add_systems(Tick, chat::broadcast_message.in_set(ChatSet::Done).after(crate::chat::announce_join_quit))
        .add_systems(Startup, register_commands.after(CommandRegistry::init))
        .add_systems(Startup, item_use::register_use_rules.after(crate::registry::item_registry::ItemRegistry::init))
        .add_systems(Startup, shield::register_shield_items.after(crate::registry::item_registry::ItemRegistry::init))
        .add_systems(Startup, melee::register_smash_items.after(crate::registry::item_registry::ItemRegistry::init))
        .add_systems(Startup, brush::register_brush_items.after(crate::registry::item_registry::ItemRegistry::init))
        .add_systems(Startup, crossbow::register_chargers.after(crate::registry::item_registry::ItemRegistry::init))
        .add_systems(Tick, crossbow::send_charge_finished.in_set(GameSet::Broadcast))
        .add_systems(Tick, shield::decode_swings.in_set(GameSet::Input))
        .add_systems(Tick, (shield::send_item_cooldowns, shield::send_own_shield_flags).in_set(GameSet::Broadcast))
        .insert_resource(ChunkPipeline::new(chunks::build_payload))
        .add_observer(chunks::track_world_state)
        .add_systems(Tick, blob_cache::handle_cache_status.in_set(GameSet::Connection))
        .add_systems(Tick, blob_cache::handle_blob_status.in_set(ChunkSet::Decode))
        .add_systems(Tick, (chunks::send_dimension_switches, chunks::send_view_updates).chain().in_set(ChunkSet::Notify))
        .add_systems(Tick, chunks::handle_sub_chunk_request.in_set(ChunkSet::Respond))
        .add_systems(Tick, commands::send_soft_enum_updates)
        .add_systems(Tick, item_use::decode_item_use.in_set(GameSet::Input).before(crate::command::dispatch::CommandSet::Request))
        .add_systems(Tick, item_use::decode_item_use_on_block.in_set(GameSet::Input))
        .add_systems(Tick, (player::send_teleports, player::send_form_requests))
        .add_systems(Tick, player::send_impulses.in_set(GameSet::Broadcast))
        .add_systems(Tick, (presentation::send_sounds, presentation::send_particles, potion::send_cloud_radius).in_set(GameSet::Broadcast))
        .add_systems(Tick, crate::world::announce::broadcast_rule_changes.in_set(GameSet::Broadcast))
        .add_systems(Tick, riding::decode_stop_riding.in_set(GameSet::Input))
        .add_message::<skin::PlayerSkinChangedMessage>()
        .add_systems(Tick, skin::handle_skin_changes.in_set(GameSet::Input))
        .add_systems(Tick, riding::send_links.in_set(GameSet::Broadcast))
        .add_systems(Tick, scoreboard::sync_scoreboard.in_set(GameSet::Broadcast))
        .add_systems(Tick, (gamemode::sync_gamemode, gamemode::sync_fly_speed, input_lock::sync_input_locks).in_set(GameSet::Actors))
        .add_systems(Tick, movement::apply_equipment.in_set(GameSet::Actors).before(MovementSet::Simulate))
        .add_systems(Tick, interaction::decode_attack_requests.in_set(InteractionSet::Decode))
        .add_systems(Tick, (movement::send_corrections, movement::send_resyncs).in_set(MovementSet::Encode).run_if(movement_enabled))
        .add_systems(Tick, movement::send_movement_kicks.in_set(MovementSet::Encode))
        .add_systems(Tick, movement::send_forced_moves.in_set(GameSet::Broadcast));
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
