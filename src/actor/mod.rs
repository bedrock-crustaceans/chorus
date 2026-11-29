use crate::Tick;
use crate::entity::components::actor_id::ActorIndex;
use crate::player::health::DamageSet;
use crate::schedule::GameSet;
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod ai;
pub mod hostile;
pub mod item;
pub mod kind;
pub mod mob;
pub mod orb;
pub mod physics;
pub mod player;
pub mod properties;
pub mod spawning;
pub mod storage;
pub mod viewers;

pub struct ActorPlugin;

impl Plugin for ActorPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_insert_with(kind::ActorRegistry::vanilla);
        app.init_resource::<ActorIndex>()
            .init_resource::<properties::ActorPropertyRegistry>()
            .init_resource::<ai::AiRng>()
            .init_resource::<ai::BrainBudget>()
            .init_resource::<spawning::SpawnRng>()
            .init_resource::<spawning::PassiveSpawned>()
            .init_resource::<storage::ActorLoadQueue>()
            .add_observer(ActorIndex::track_actor_added)
            .add_observer(ActorIndex::track_actor_removed)
            .add_message::<viewers::ActorShown>()
            .add_message::<hostile::MobAttackMessage>()
            .add_systems(
                Tick,
                (
                    storage::load_chunk_actors.run_if(storage::has_available_chunks),
                    storage::save_unloaded_chunk_actors.run_if(storage::has_unloaded_chunks),
                    player::handle_player_joins,
                    player::handle_player_quits,
                    crate::player::persistence::save_quitting_players,
                    (
                        item::spawn_block_drops,
                        item::spawn_destroyed_block_drops,
                        item::spawn_player_drops,
                        item::drop_inventory_on_death,
                        orb::spawn_block_experience,
                        orb::lose_experience_on_death,
                    )
                        .chain(),
                    item::tick_item_entities,
                    (orb::tick_orbs, orb::attract_orbs).chain(),
                    ai::run_brains.before(DamageSet::Request),
                    physics::apply_physics,
                    item::merge_item_entities,
                    item::handle_item_pickup,
                    (orb::merge_orbs, orb::handle_orb_pickup).chain(),
                    (
                        (spawning::spawn_hostiles, spawning::spawn_passives, spawning::despawn_distant_hostiles, viewers::update_viewers).chain(),
                        kind::sync_summon_enum,
                        kind::send_actor_spawns,
                        player::send_player_spawns,
                        properties::broadcast_property_changes,
                    )
                        .chain(),
                    (
                        player::broadcast_gamemode_changes,
                        player::sync_using_item,
                        player::broadcast_player_flags,
                        player::broadcast_equipment,
                        player::broadcast_swings,
                    )
                        .chain(),
                    viewers::broadcast_movement,
                    viewers::despawn_actors,
                )
                    .chain()
                    .in_set(GameSet::Actors),
            )
            .add_systems(Tick, (hostile::resolve_mob_attacks, spawning::burn_in_daylight).in_set(DamageSet::Request));
    }
}
