use crate::Tick;
use crate::actor::viewers::ActorSet;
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
            .add_message::<viewers::ActorHidden>()
            .add_message::<viewers::ActorRemoved>()
            .add_message::<item::ItemStackChangedMessage>()
            .add_message::<hostile::MobAttackMessage>()
            .add_message::<viewers::ActorSwingMessage>()
            .add_message::<viewers::ActorBurningMessage>()
            .add_message::<orb::ExperienceOrbChangedMessage>()
            .add_message::<orb::ExperienceCollectedMessage>()
            .configure_sets(Tick, DamageSet::Request.before(ActorSet::Notify))
            .configure_sets(
                Tick,
                (
                    ActorSet::Load,
                    ActorSet::Join,
                    ActorSet::Simulate,
                    ActorSet::Show,
                    ActorSet::Notify,
                    ActorSet::Move,
                    ActorSet::Despawn,
                    ActorSet::Remove,
                )
                    .chain()
                    .in_set(GameSet::Actors),
            )
            .add_systems(
                Tick,
                (
                    storage::load_chunk_actors.run_if(storage::has_available_chunks),
                    storage::save_unloaded_chunk_actors.run_if(storage::has_unloaded_chunks),
                    player::track_joined_players,
                    crate::player::persistence::save_quitting_players,
                )
                    .chain()
                    .in_set(ActorSet::Load),
            )
            .add_systems(
                Tick,
                (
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
                    (spawning::spawn_hostiles, spawning::spawn_passives, spawning::despawn_distant_hostiles, viewers::update_viewers).chain(),
                )
                    .chain()
                    .in_set(ActorSet::Simulate),
            )
            .add_systems(Tick, kind::sync_summon_enum.in_set(ActorSet::Show))
            .add_systems(Tick, player::sync_using_item.in_set(ActorSet::Notify).before(crate::vanilla::actor::broadcast_player_flags))
            .add_systems(Tick, viewers::despawn_actors.in_set(ActorSet::Despawn))
            .add_systems(Tick, (hostile::resolve_mob_attacks, spawning::burn_in_daylight).in_set(DamageSet::Request));
    }
}
