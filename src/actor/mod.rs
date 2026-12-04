use crate::entity::components::actor_id::ActorIndex;
use crate::player::health::DamageStage;
use crate::schedule::{ActorStage, Actors, BlockStage, Blocks, DimensionStage, Dimensions, Finish, FinishStage};
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod ai;
pub mod crowding;
pub mod fire;
pub mod firework;
pub mod fishing;
pub mod hostile;
pub mod item;
pub mod kind;
pub mod locomotion;
pub mod mob;
pub mod orb;
pub mod physics;
pub mod player;
pub mod projectile;
pub mod properties;
pub mod query;
pub mod retrieval;
pub mod riding;
pub mod spatial;
pub mod spawning;
pub mod storage;
pub mod ticking;
pub mod viewers;
pub mod wetness;

pub struct ActorPlugin;

impl Plugin for ActorPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_insert_with(kind::ActorRegistry::vanilla);
        app.add_plugins(projectile::ProjectilePlugin);
        app.add_plugins(fishing::FishingPlugin);
        app.add_plugins(retrieval::RetrievalPlugin);
        app.add_plugins(firework::FireworkPlugin);
        app.init_resource::<ActorIndex>()
            .add_message::<crate::item::ItemTakenMessage>()
            .init_resource::<properties::ActorPropertyRegistry>()
            .init_resource::<ai::AiRng>()
            .init_resource::<ai::BrainBudget>()
            .init_resource::<locomotion::MobSimulator>()
            .init_resource::<spawning::SpawnRng>()
            .init_resource::<fire::FireRules>()
            .init_resource::<spawning::PassiveSpawned>()
            .init_resource::<storage::ActorLoadQueue>()
            .add_observer(ActorIndex::track_actor_added)
            .add_observer(ActorIndex::track_actor_removed)
            .add_message::<viewers::ActorShown>()
            .add_message::<viewers::ActorHidden>()
            .add_message::<viewers::ActorRemoved>()
            .add_message::<item::ItemStackChangedMessage>()
            .add_message::<hostile::MobAttackMessage>()
            .add_message::<riding::MountRequest>()
            .add_message::<riding::DismountRequest>()
            .add_message::<riding::RideLinkMessage>()
            .add_message::<viewers::ActorSwingMessage>()
            .add_message::<viewers::ActorBurningMessage>()
            .add_message::<fire::SetOnFireMessage>()
            .add_message::<orb::ExperienceOrbChangedMessage>()
            .add_message::<orb::ExperienceCollectedMessage>()
            .add_systems(
                Dimensions,
                (viewers::update_viewers, player::track_joined_players, kind::sync_summon_enum)
                    .chain()
                    .in_set(DimensionStage::Replicate),
            )
            .add_systems(
                Blocks,
                (
                    storage::chunk_actor_systems().in_set(BlockStage::Load).after(crate::world::tick_area::update_ticking_chunks),
                    (spawning::spawn_hostiles, spawning::spawn_passives).run_if(crate::GameFeatures::mob_spawning).in_set(BlockStage::Spawn),
                ),
            )
            .add_systems(
                Actors,
                (
                    (
                        item::spawn_block_drops,
                        item::spawn_destroyed_block_drops,
                        item::spawn_player_drops,
                        orb::spawn_block_experience,
                        orb::spawn_earned_experience,
                    )
                        .chain(),
                    item::tick_item_entities,
                    (orb::tick_orbs, orb::attract_orbs).chain(),
                    (crowding::push_crowds, locomotion::move_mobs, ai::run_brains, locomotion::control_mobs)
                        .chain()
                        .before(DamageStage::Request),
                    physics::apply_physics,
                    item::merge_item_entities,
                    item::handle_item_pickup,
                    (orb::merge_orbs, orb::handle_orb_pickup).chain(),
                    spawning::despawn_distant_hostiles,
                )
                    .chain()
                    .in_set(ActorStage::Tick),
            )
            .add_systems(Actors, (item::drop_inventory_on_death, orb::lose_experience_on_death).chain().in_set(DamageStage::Done))
            .add_systems(Actors, (fire::ignite, fire::tick_burning, fire::sync_player_fire).chain().in_set(DamageStage::Resolve))
            .add_systems(
                Actors,
                (hostile::resolve_mob_attacks.run_if(crate::GameFeatures::combat), spawning::burn_in_daylight).in_set(DamageStage::Request),
            )
            .add_systems(Actors, player::sync_using_item.in_set(ActorStage::Sync).before(crate::vanilla::actor::broadcast_player_flags))
            .add_systems(Actors, viewers::despawn_actors.in_set(ActorStage::Remove))
            .add_systems(Finish, crate::player::persistence::save_quitting_players.in_set(FinishStage::Cleanup));
    }
}
