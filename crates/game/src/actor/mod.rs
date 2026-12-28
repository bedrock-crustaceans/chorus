use crate::entity::components::actor_id::ActorIndex;
use crate::player::health::DamageStage;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::schedule::{ActorStage, Actors, BlockStage, Blocks, DimensionStage, Dimensions, Finish, FinishStage, Receive, ReceiveStage, ReplicateStage, SyncStage, SyncSystems};
use bedrock::protocol::v662::packets::EmoteListPacket;
use bedrock::protocol::v729::packets::EmotePacket;
use bedrock::protocol::v898::packets::InteractPacket;
use bedrock::protocol::v975::packets::ActorEventPacket;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoSystem;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};

pub mod ai;
pub mod crowding;
pub mod display;
pub mod fire;
pub mod history;
pub mod hostile;
pub mod item;
pub mod kind;
pub mod locomotion;
pub mod mob;
pub mod movement_sync;
pub mod net;
pub mod orb;
pub mod physics;
pub mod player;
pub mod query;
pub mod riding;
pub mod spawning;
pub mod storage;
pub mod targeting;
pub mod ticking;
pub mod viewers;
pub mod wetness;

pub use chorus_actor::{identifiers, properties, spatial};

pub struct ActorPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpawnSystems {
    PlayerLists,
    Actors,
}

impl Plugin for ActorPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::health::Health, history::BodyHistory>();
        app.register_required_components::<crate::player::Player, crate::player::experience::Experience>();
        app.register_required_components::<crate::item::item_entity::ItemEntity, item::ClientItemAges>();
        app.register_required_components::<crate::player::Player, crate::player::SyncedEquipment>();
        app.register_required_components::<crate::player::Player, crate::player::SyncedVisibleEffects>();
        app.register_required_components::<crate::player::Player, crate::player::PlayerEmotes>();
        app.world_mut().get_resource_or_init::<kind::ActorRegistry>();
        app.init_resource::<ActorIndex>()
            .add_message::<crate::item::ItemTaken>()
            .init_resource::<properties::ActorPropertyRegistry>()
            .init_resource::<ai::AiRng>()
            .init_resource::<ai::BrainBudget>()
            .init_resource::<locomotion::MobSimulator>()
            .init_resource::<spawning::SpawnRng>()
            .init_resource::<fire::FireRules>()
            .init_resource::<spawning::PassiveSpawned>()
            .init_resource::<storage::ActorLoading>()
            .init_resource::<storage::UnlistedActors>()
            .add_observer(ActorIndex::track_actor_added)
            .add_observer(ActorIndex::track_actor_removed)
            .add_message::<viewers::ActorShown>()
            .add_message::<viewers::ActorHidden>()
            .add_message::<viewers::ActorRemoved>()
            .add_message::<item::ItemStackChanged>()
            .add_message::<hostile::MobAttacked>()
            .add_message::<riding::MountRequest>()
            .add_message::<riding::DismountRequest>()
            .add_message::<riding::RideLinked>()
            .add_message::<viewers::ActorSwung>()
            .add_message::<viewers::ViewsChanged>()
            .add_message::<viewers::ActorBurningChanged>()
            .add_message::<fire::SetOnFireRequest>()
            .add_message::<crate::player::ArmorChanged>()
            .add_message::<orb::ExperienceOrbChanged>()
            .add_message::<orb::ExperienceCollected>()
            .add_systems(
                Dimensions,
                (
                    viewers::forget_actors_after_dimension_switch,
                    viewers::update_viewers.pipe(viewers::admit_viewers),
                    item::renew_client_item_lifespans,
                    player::track_joined_players,
                    kind::sync_summon_enum,
                )
                    .chain()
                    .in_set(DimensionStage::Replicate)
                    .before(ReplicateStage::Despawn),
            )
            .add_systems(Blocks, storage::chunk_actor_systems().in_set(BlockStage::Load).after(crate::world::tick_area::TickingChunkSystems))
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
                    (
                        crowding::push_crowds,
                        locomotion::move_mobs,
                        ai::reach_of_mobs.pipe(targeting::ask_targets),
                        ai::run_brains,
                        locomotion::control_mobs,
                    )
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
            .add_systems(Actors, (hostile::resolve_mob_attacks, spawning::burn_in_daylight).in_set(DamageStage::Request))
            .add_systems(Actors, player::sync_using_item.in_set(ActorStage::Sync).before(SyncSystems))
            .add_systems(Actors, viewers::despawn_actors.in_set(ActorStage::Remove))
            .add_systems(
                Finish,
                (crate::player::experience::sync::play_level_ups, crate::player::experience::sync::sync_experience).in_set(FinishStage::Send),
            );
        app.route_packet::<ActorEventPacket<BedrockProtocol>>()
            .route_packet::<AnimatePacket<BedrockProtocol>>()
            .route_packet::<EmotePacket<BedrockProtocol>>()
            .route_packet::<EmoteListPacket<BedrockProtocol>>()
            .route_packet::<InteractPacket<BedrockProtocol>>()
            .add_message::<net::ActorEventEchoed>()
            .add_systems(
                Receive,
                (net::decode_reported_actor_events, net::handle_emote_lists, riding::net::decode_stop_riding).in_set(ReceiveStage::Decode),
            )
            .configure_sets(Dimensions, (SpawnSystems::PlayerLists, SpawnSystems::Actors).chain().in_set(ReplicateStage::Spawn))
            .add_systems(Dimensions, (net::send_actor_removed, net::send_actor_hidden).chain().in_set(ReplicateStage::Despawn))
            .add_systems(
                Dimensions,
                (net::send_player_spawns, net::send_actor_spawns, riding::net::send_links_to_new_viewers)
                    .chain()
                    .in_set(SpawnSystems::Actors),
            )
            .add_systems(Dimensions, net::player_list_systems().in_set(SpawnSystems::PlayerLists))
            .add_systems(Actors, (movement_sync::broadcast_movement, history::record_bodies).in_set(SyncStage::Movement))
            .add_systems(
                Actors,
                (
                    net::broadcast_gamemode_changes,
                    net::broadcast_property_changes,
                    net::broadcast_player_flags,
                    net::broadcast_equipment,
                    net::broadcast_swings,
                    net::broadcast_emotes,
                    net::send_actor_swings,
                    net::send_burning_changes,
                    net::send_fuse_times,
                    net::send_orb_value_changes,
                    net::send_experience_collected,
                    net::send_item_taken,
                    net::send_item_stack_sizes,
                    riding::net::send_links,
                    net::send_item_consuming,
                    net::send_echoed_actor_events,
                )
                    .in_set(SyncStage::State),
            );
    }

    fn finish(&self, app: &mut App) {
        let mut kinds = app.world_mut().resource_mut::<kind::ActorRegistry>();
        for (engine_kind, numeric_id) in [
            (item::ITEM_KIND, crate::protocol::identifiers::ITEM_ACTOR_NUMERIC_ID),
            (orb::ORB_KIND, crate::protocol::identifiers::XP_ORB_ACTOR_NUMERIC_ID),
        ] {
            if kinds.client(engine_kind.identifier).is_none() {
                kinds.register_client(
                    crate::actor::identifiers::ClientActor::new(engine_kind.identifier)
                        .numeric_id(numeric_id)
                        .summonable(engine_kind.summonable),
                );
            }
            if kinds.get(engine_kind.identifier).is_none() {
                kinds.register(engine_kind);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::codec::Packet;
    use crate::protocol::routing::PacketRoutes;

    #[test]
    fn actor_plugin_routes_animate_and_emote_packets() {
        let mut app = App::new();
        app.add_plugins(ActorPlugin);
        let routes = app.world().resource::<PacketRoutes>();
        assert!(routes.is_routed(AnimatePacket::<BedrockProtocol>::ID));
        assert!(routes.is_routed(EmotePacket::<BedrockProtocol>::ID));
        assert!(routes.is_routed(EmoteListPacket::<BedrockProtocol>::ID));
    }
}
