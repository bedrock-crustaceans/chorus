use crate::actor::viewers::{Despawn, Hidden, SeesHidden, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::level::world_state::WorldState;
use crate::level::{DefaultLevel, Dimension, DimensionId, DimensionIndex, InLevel};
use crate::network::handler::play::QuitAnnounced;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::chunk_view::ChunkView;
use crate::player::effect::{EffectKind, Effects};
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::identity::PlayerIdentity;
use crate::protocol::BedrockProtocol;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::chunks::net::ClientWorldState;
use crate::world::locator::{LocatorBar, LocatorBarRules, PlayerWaypointColor, WaypointColor, WaypointId, update_flags};
use bedrock::protocol::v975::packets::{LocatorBarPacket, LocatorBarPayload, LocatorBarPayloadAction, LocatorBarWaypoint, LocatorBarWaypointWorldPosition};
use bevy_ecs::prelude::{Entity, Has, Local, Query, Res, ResMut, Resource, Without};
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use glam::{Vec2, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
struct SentWaypoint {
    position: Vec3,
    network_dimension: i32,
    texture_path: Option<String>,
    icon_size: Option<Vec2>,
    color: Option<WaypointColor>,
    client_authority: bool,
    entity_unique_id: Option<i64>,
    next_position_tick: u64,
}

#[derive(Default, Debug)]
struct ViewerState {
    dimension: Option<DimensionId>,
    network_dimension: Option<i32>,
    sent: FxHashMap<Uuid, SentWaypoint>,
}

#[derive(Resource, Default, Debug)]
pub struct LocatorBarSync {
    viewers: FxHashMap<Entity, ViewerState>,
}

struct PlayerSnapshot {
    entity: Entity,
    unique_id: i64,
    handle: Uuid,
    position: Vec3,
    dimension: DimensionId,
    network_dimension: i32,
    view_radius_blocks: f32,
    gamemode: Gamemode,
    hidden: bool,
    sees_hidden: bool,
    concealed: bool,
    is_loading: bool,
    color: WaypointColor,
    rule_enabled: bool,
}

struct DesiredWaypoint {
    handle: Uuid,
    position: Vec3,
    network_dimension: i32,
    texture_path: Option<String>,
    icon_size: Option<Vec2>,
    color: Option<WaypointColor>,
    client_authority: bool,
    entity_unique_id: Option<i64>,
    throttle_position: bool,
}

#[derive(QueryData)]
pub struct SyncPlayer {
    entity: Entity,
    actor: &'static ActorId,
    transform: &'static Transform,
    dimension: &'static DimensionId,
    gamemode: Option<&'static Gamemode>,
    flags: Option<&'static PlayerFlags>,
    effects: Option<&'static Effects>,
    inventory: Option<&'static PlayerInventory>,
    identity: Option<&'static PlayerIdentity>,
    color_override: Option<&'static PlayerWaypointColor>,
    chunk_view: Option<&'static ChunkView>,
    client_state: Option<&'static ClientWorldState>,
    hidden: Has<Hidden>,
    sees_hidden: Has<SeesHidden>,
    dead: Has<Dead>,
}

type SyncPlayerQuery<'w, 's> = Query<'w, 's, SyncPlayer, (Without<Despawn>, Without<QuitAnnounced>)>;

#[derive(SystemParam)]
pub struct LocatorWorld<'w, 's> {
    server: Option<Res<'w, ServerState>>,
    items: Option<Res<'w, ItemRegistry>>,
    default_level: Option<Res<'w, DefaultLevel>>,
    dim_index: Option<Res<'w, DimensionIndex>>,
    in_level: Query<'w, 's, &'static InLevel>,
    dimensions: Query<'w, 's, &'static Dimension>,
    world_states: Query<'w, 's, &'static WorldState>,
}

#[derive(Default)]
pub struct SyncScratch {
    snapshots: Vec<PlayerSnapshot>,
    active_entities: FxHashSet<Entity>,
    desired_handles: FxHashSet<Uuid>,
    payloads: Vec<LocatorBarPayload>,
    fallback_tick: u64,
}

fn direction_angle(from: Vec3, to: Vec3) -> f32 {
    let from_len_sq = from.length_squared();
    let to_len_sq = to.length_squared();
    if from_len_sq < 1e-8 || to_len_sq < 1e-8 {
        return f32::INFINITY;
    }
    let cos = (from.dot(to) / (from_len_sq * to_len_sq).sqrt()).clamp(-1.0, 1.0);
    cos.acos()
}

fn should_update_player_position(viewer_pos: Vec3, sent_pos: Vec3, current_pos: Vec3, tick: u64, next_position_tick: u64, rules: &LocatorBarRules) -> bool {
    if tick < next_position_tick {
        return false;
    }
    let min_move_sq = rules.min_move_distance * rules.min_move_distance;
    if current_pos.distance_squared(sent_pos) < min_move_sq {
        return false;
    }
    let angle = direction_angle(sent_pos - viewer_pos, current_pos - viewer_pos);
    if angle > rules.position_angle_threshold_radians {
        return true;
    }
    let prev_dist = sent_pos.distance(viewer_pos);
    let curr_dist = current_pos.distance(viewer_pos);
    (curr_dist - prev_dist).abs() >= rules.position_distance_threshold
}

fn remove_payload(handle: Uuid) -> LocatorBarPayload {
    LocatorBarPayload {
        group_handle: handle,
        waypoint: LocatorBarWaypoint {
            update_flag: 0,
            visible: None,
            world_position: None,
            texture_path: None,
            icon_size: None,
            color: None,
            client_authority: None,
            entity_unique_id: None,
        },
        action: LocatorBarPayloadAction::Remove,
    }
}

fn add_payload(desired: &DesiredWaypoint) -> LocatorBarPayload {
    // Client silently drops Add payloads unless all six update flag bits (0x3f) are set.
    LocatorBarPayload {
        group_handle: desired.handle,
        waypoint: LocatorBarWaypoint {
            update_flag: update_flags::ALL,
            visible: Some(true),
            world_position: Some(LocatorBarWaypointWorldPosition {
                position: (desired.position.x, desired.position.y, desired.position.z),
                dimension: desired.network_dimension,
            }),
            texture_path: desired.texture_path.clone(),
            icon_size: desired.icon_size.map(|size| (size.x, size.y)),
            color: desired.color.map(WaypointColor::to_argb_i32),
            client_authority: Some(desired.client_authority),
            entity_unique_id: desired.entity_unique_id,
        },
        action: LocatorBarPayloadAction::Add,
    }
}

fn diff_update(viewer_pos: Vec3, sent: &mut SentWaypoint, desired: &DesiredWaypoint, tick: u64, rules: &LocatorBarRules) -> Option<LocatorBarPayload> {
    let mut flag = 0u32;
    let mut world_position = None;
    let mut texture_path = None;
    let mut icon_size = None;
    let mut color = None;
    let mut client_authority = None;
    let mut entity_unique_id = None;

    let authority_changed = desired.client_authority != sent.client_authority;
    if authority_changed {
        flag |= update_flags::CLIENT_POSITION_AUTHORITY;
        client_authority = Some(desired.client_authority);
        sent.client_authority = desired.client_authority;
        if desired.client_authority {
            entity_unique_id = desired.entity_unique_id;
        }
    }

    let entity_changed = desired.entity_unique_id != sent.entity_unique_id;
    if entity_changed {
        sent.entity_unique_id = desired.entity_unique_id;
        entity_unique_id = desired.entity_unique_id;
    }

    let position_changed = if desired.network_dimension != sent.network_dimension {
        true
    } else if desired.client_authority {
        false
    } else if authority_changed {
        true
    } else if desired.throttle_position {
        should_update_player_position(viewer_pos, sent.position, desired.position, tick, sent.next_position_tick, rules)
    } else {
        desired.position != sent.position
    };

    if position_changed {
        flag |= update_flags::POSITION;
        world_position = Some(LocatorBarWaypointWorldPosition {
            position: (desired.position.x, desired.position.y, desired.position.z),
            dimension: desired.network_dimension,
        });
        sent.position = desired.position;
        sent.network_dimension = desired.network_dimension;
        if desired.throttle_position {
            sent.next_position_tick = tick.saturating_add(rules.update_interval_ticks);
        }
    }

    if desired.texture_path != sent.texture_path {
        flag |= update_flags::TEXTURE_PATH;
        texture_path = desired.texture_path.clone();
        sent.texture_path = desired.texture_path.clone();
    }

    if desired.icon_size != sent.icon_size {
        flag |= update_flags::ICON_SIZE;
        icon_size = desired.icon_size.map(|size| (size.x, size.y));
        sent.icon_size = desired.icon_size;
    }

    if desired.color != sent.color {
        flag |= update_flags::COLOR;
        color = desired.color.map(WaypointColor::to_argb_i32);
        sent.color = desired.color;
    }

    if flag == 0 && !entity_changed {
        return None;
    }

    Some(LocatorBarPayload {
        group_handle: desired.handle,
        waypoint: LocatorBarWaypoint {
            update_flag: flag,
            visible: None,
            world_position,
            texture_path,
            icon_size,
            color,
            client_authority,
            entity_unique_id,
        },
        action: LocatorBarPayloadAction::Update,
    })
}

fn can_viewer_see_player(viewer: &PlayerSnapshot, target: &PlayerSnapshot) -> bool {
    if viewer.entity == target.entity || viewer.dimension != target.dimension {
        return false;
    }
    if target.concealed {
        return false;
    }
    if target.hidden && !viewer.sees_hidden {
        return false;
    }
    if !target.gamemode.visible() && !viewer.sees_hidden && viewer.gamemode.visible() {
        return false;
    }
    true
}

fn resolve_network_dimension(dimension: DimensionId, client_state: Option<&ClientWorldState>, dim_index: Option<&DimensionIndex>, dimensions: &Query<&Dimension>) -> i32 {
    let dim_entity = dim_index.and_then(|index| index.get(dimension));
    let dim = dim_entity.and_then(|entity| dimensions.get(entity).ok());
    if let Some(client_state) = client_state
        && dim.is_none_or(|dim| dim.network_ids().contains(&client_state.network_dimension()))
    {
        return client_state.network_dimension();
    }
    dim.map_or(dimension.0, Dimension::network_id)
}

fn resolve_locator_rule(dimension: DimensionId, dim_index: Option<&DimensionIndex>, in_level: &Query<&InLevel>, default_level: Option<&DefaultLevel>, world_states: &Query<&WorldState>) -> bool {
    let level = dim_index
        .and_then(|index| index.get(dimension))
        .and_then(|entity| in_level.get(entity).ok())
        .map(|in_level| in_level.0)
        .or_else(|| default_level.map(|default| default.0));
    level.and_then(|level| world_states.get(level).ok()).is_none_or(|state| state.rules.locator_bar)
}

pub fn sync_locator_bar(
    bar: Res<LocatorBar>,
    rules: Res<LocatorBarRules>,
    mut sync: ResMut<LocatorBarSync>,
    world: LocatorWorld,
    viewers_query: Query<&Viewers>,
    players: SyncPlayerQuery,
    mut sessions: Query<&mut Session>,
    mut scratch: Local<SyncScratch>,
) {
    let raw_tick = world.server.as_deref().map_or_else(
        || {
            let current = scratch.fallback_tick;
            scratch.fallback_tick = current.saturating_add(1);
            current as i64
        },
        ServerState::tick,
    );
    let tick = raw_tick.max(0) as u64;

    let SyncScratch {
        snapshots,
        active_entities,
        desired_handles,
        payloads,
        ..
    } = &mut *scratch;
    snapshots.clear();
    active_entities.clear();

    for player in &players {
        let Ok(session) = sessions.get(player.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        active_entities.insert(player.entity);

        let sneaking = player.flags.is_some_and(|flags| flags.sneaking);
        let invisible = player.flags.is_some_and(|flags| flags.invisible) || player.effects.is_some_and(|effects| effects.get(EffectKind::Invisibility).is_some());
        let policy_concealed = !rules.player_conceal_checks.is_empty()
            && player
                .inventory
                .zip(world.items.as_deref())
                .is_some_and(|(inventory, items)| rules.player_conceal_checks.iter().any(|check| check(inventory, items)));

        let color = player
            .color_override
            .map(|override_color| override_color.0)
            .unwrap_or_else(|| WaypointColor::from_uuid(player.identity.map_or_else(|| WaypointId::for_player(player.actor.unique_id).0, PlayerIdentity::uuid)));

        let network_dimension = resolve_network_dimension(*player.dimension, player.client_state, world.dim_index.as_deref(), &world.dimensions);
        let rule_enabled = resolve_locator_rule(*player.dimension, world.dim_index.as_deref(), &world.in_level, world.default_level.as_deref(), &world.world_states);
        let view_radius_blocks = player.chunk_view.map_or(0.0, |view| (view.radius.max(0) as f32) * 16.0);
        let is_loading = player.client_state.is_some_and(|state| state.is_loading(raw_tick));

        snapshots.push(PlayerSnapshot {
            entity: player.entity,
            unique_id: player.actor.unique_id,
            handle: WaypointId::for_player(player.actor.unique_id).0,
            position: player.transform.position,
            dimension: *player.dimension,
            network_dimension,
            view_radius_blocks,
            gamemode: player.gamemode.copied().unwrap_or_default(),
            hidden: player.hidden,
            sees_hidden: player.sees_hidden,
            concealed: player.dead || sneaking || invisible || policy_concealed,
            is_loading,
            color,
            rule_enabled,
        });
    }

    sync.viewers.retain(|entity, _| active_entities.contains(entity));

    for viewer in snapshots.iter() {
        let viewer_state = sync.viewers.entry(viewer.entity).or_default();
        payloads.clear();
        desired_handles.clear();

        let switched_dimension = viewer_state.dimension.is_some_and(|prev| prev != viewer.dimension) || viewer_state.network_dimension.is_some_and(|prev| prev != viewer.network_dimension);
        if switched_dimension {
            for handle in viewer_state.sent.keys().copied() {
                payloads.push(remove_payload(handle));
            }
            viewer_state.sent.clear();
        }
        viewer_state.dimension = Some(viewer.dimension);
        viewer_state.network_dimension = Some(viewer.network_dimension);

        if !viewer.is_loading {
            if rules.player_waypoints && viewer.rule_enabled {
                let authority_range = viewer.view_radius_blocks * rules.client_authority_factor;
                for target in snapshots.iter() {
                    if !can_viewer_see_player(viewer, target) {
                        continue;
                    }
                    let distance = viewer.position.distance(target.position);
                    let in_viewers = viewers_query.get(target.entity).is_ok_and(|viewers| viewers.0.contains(&viewer.entity));
                    let client_authority = in_viewers && authority_range > 0.0 && distance < authority_range;
                    let tier = LocatorBarRules::select_texture(&rules.player_texture_tiers, distance);
                    let desired = DesiredWaypoint {
                        handle: target.handle,
                        position: target.position,
                        network_dimension: viewer.network_dimension,
                        texture_path: tier.map(|tier| tier.texture_path.clone()),
                        icon_size: tier.map(|tier| tier.icon_size),
                        color: Some(target.color),
                        client_authority,
                        entity_unique_id: Some(target.unique_id),
                        throttle_position: true,
                    };
                    apply_desired(viewer.position, viewer_state, &desired, tick, &rules, desired_handles, payloads);
                }
            }

            for (id, waypoint) in bar.iter() {
                if !waypoint.visible || waypoint.dimension != viewer.dimension || !waypoint.audience.includes(viewer.entity) {
                    continue;
                }
                let (texture_path, icon_size) = if waypoint.texture_path.is_some() || waypoint.icon_size.is_some() {
                    (waypoint.texture_path.clone(), waypoint.icon_size)
                } else {
                    let distance = viewer.position.distance(waypoint.position);
                    let tier = LocatorBarRules::select_texture(&rules.default_custom_texture_tiers, distance);
                    (tier.map(|tier| tier.texture_path.clone()), tier.map(|tier| tier.icon_size))
                };
                let desired = DesiredWaypoint {
                    handle: id.0,
                    position: waypoint.position,
                    network_dimension: viewer.network_dimension,
                    texture_path,
                    icon_size,
                    color: waypoint.color,
                    client_authority: false,
                    entity_unique_id: None,
                    throttle_position: false,
                };
                apply_desired(viewer.position, viewer_state, &desired, tick, &rules, desired_handles, payloads);
            }

            viewer_state.sent.retain(|handle, _| {
                if desired_handles.contains(handle) {
                    true
                } else {
                    payloads.push(remove_payload(*handle));
                    false
                }
            });
        }

        if !payloads.is_empty()
            && let Ok(mut session) = sessions.get_mut(viewer.entity)
        {
            session.send(BedrockProtocol::LocatorBarPacket(LocatorBarPacket { waypoints: payloads.clone() }.into()));
        }
    }
}

fn apply_desired(
    viewer_pos: Vec3,
    viewer_state: &mut ViewerState,
    desired: &DesiredWaypoint,
    tick: u64,
    rules: &LocatorBarRules,
    desired_handles: &mut FxHashSet<Uuid>,
    payloads: &mut Vec<LocatorBarPayload>,
) {
    desired_handles.insert(desired.handle);
    if let Some(sent) = viewer_state.sent.get_mut(&desired.handle) {
        if let Some(update) = diff_update(viewer_pos, sent, desired, tick, rules) {
            payloads.push(update);
        }
    } else {
        payloads.push(add_payload(desired));
        viewer_state.sent.insert(
            desired.handle,
            SentWaypoint {
                position: desired.position,
                network_dimension: desired.network_dimension,
                texture_path: desired.texture_path.clone(),
                icon_size: desired.icon_size,
                color: desired.color,
                client_authority: desired.client_authority,
                entity_unique_id: desired.entity_unique_id,
                next_position_tick: if desired.throttle_position { tick.saturating_add(rules.update_interval_ticks) } else { 0 },
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::NetworkLimitsConfig;
    use crate::network::session::login::LoginConfig;
    use crate::network::session::state::SessionStateChanged;
    use crate::network::transport::SessionId;
    use crate::player::effect::ActiveEffect;
    use crate::world::locator::{Waypoint, WaypointTextureTier};
    use crate::world::test_levels::{FIRST, SECOND, two_levels};
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bevy_app::App;
    use bevy_ecs::message::MessageWriter;
    use bevy_ecs::system::RunSystemOnce;
    use std::collections::HashSet;
    use std::sync::Arc;

    fn locator_app() -> App {
        let mut app = App::new();
        app.insert_resource(ServerState::new())
            .init_resource::<LocatorBar>()
            .init_resource::<LocatorBarRules>()
            .init_resource::<LocatorBarSync>()
            .add_message::<SessionStateChanged>();
        app
    }

    fn spawn_player(app: &mut App, unique_id: i64, dimension: DimensionId, position: Vec3, gamemode: Gamemode) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from(unique_id.to_string()),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let entity = app
            .world_mut()
            .spawn((
                session,
                ActorId {
                    unique_id,
                    runtime_id: unique_id as u64,
                },
                Transform::at(position),
                dimension,
                gamemode,
                PlayerFlags::default(),
                Effects::default(),
                ChunkView {
                    center: Some((0, 0)),
                    radius: 4,
                    ..ChunkView::default()
                },
                Viewers::default(),
            ))
            .id();
        app.world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
            })
            .unwrap();
        entity
    }

    fn sync_and_take(app: &mut App, entity: Entity) -> Vec<LocatorBarPayload> {
        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        take_locator_payloads(app, entity)
    }

    fn take_locator_payloads(app: &mut App, entity: Entity) -> Vec<LocatorBarPayload> {
        let mut session = app.world_mut().get_mut::<Session>(entity).unwrap();
        let packets = session.queued().to_vec();
        session.take_outgoing();
        packets
            .into_iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::LocatorBarPacket(locator) => Some(locator.waypoints),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn advance_tick(app: &mut App, ticks: i64) {
        for _ in 0..ticks {
            app.world_mut().resource_mut::<ServerState>().advance_tick();
        }
    }

    #[test]
    fn packet_round_trips_through_bedrock_codec() {
        use bedrock::protocol::codec::ProtoCodec;
        use std::io::Cursor;

        let packet = LocatorBarPacket {
            waypoints: vec![
                LocatorBarPayload {
                    group_handle: WaypointId::for_player(42).0,
                    waypoint: LocatorBarWaypoint {
                        update_flag: update_flags::ALL,
                        visible: Some(true),
                        world_position: Some(LocatorBarWaypointWorldPosition {
                            position: (12.5, 64.0, -30.25),
                            dimension: 0,
                        }),
                        texture_path: Some("textures/ui/locator_bar_dot_0".to_owned()),
                        icon_size: Some((7.0, 7.0)),
                        color: Some(WaypointColor::rgb(255, 128, 0).to_argb_i32()),
                        client_authority: Some(true),
                        entity_unique_id: Some(42),
                    },
                    action: LocatorBarPayloadAction::Add,
                },
                remove_payload(WaypointId::for_player(7).0),
            ],
        };
        let mut encoded = Vec::new();
        packet.serialize(&mut encoded).unwrap();
        let decoded = LocatorBarPacket::deserialize(&mut Cursor::new(&encoded)).unwrap();
        assert_eq!(decoded.waypoints.len(), 2);
        assert_eq!(decoded.waypoints[0].group_handle, packet.waypoints[0].group_handle);
        assert_eq!(decoded.waypoints[0].waypoint.update_flag, update_flags::ALL);
        assert_eq!(decoded.waypoints[0].waypoint.entity_unique_id, Some(42));
        assert_eq!(decoded.waypoints[0].waypoint.color, Some(WaypointColor::rgb(255, 128, 0).to_argb_i32()));
        assert!(matches!(decoded.waypoints[0].action, LocatorBarPayloadAction::Add));
        assert!(matches!(decoded.waypoints[1].action, LocatorBarPayloadAction::Remove));
    }

    #[test]
    fn players_in_same_dimension_see_each_other_and_idle_ticks_send_nothing() {
        let mut app = locator_app();
        let alice = spawn_player(&mut app, 1, DimensionId(0), Vec3::new(0.0, 64.0, 0.0), Gamemode::Survival);
        let bob = spawn_player(&mut app, 2, DimensionId(0), Vec3::new(200.0, 64.0, 0.0), Gamemode::Survival);

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let to_alice = take_locator_payloads(&mut app, alice);
        let to_bob = take_locator_payloads(&mut app, bob);

        assert_eq!(to_alice.len(), 1);
        assert_eq!(to_alice[0].group_handle, WaypointId::for_player(2).0);
        assert!(matches!(to_alice[0].action, LocatorBarPayloadAction::Add));
        assert_eq!(to_alice[0].waypoint.update_flag, update_flags::ALL);
        assert_eq!(to_alice[0].waypoint.visible, Some(true));
        assert_eq!(to_alice[0].waypoint.entity_unique_id, Some(2));
        assert_eq!(to_alice[0].waypoint.client_authority, Some(false));

        assert_eq!(to_bob.len(), 1);
        assert_eq!(to_bob[0].group_handle, WaypointId::for_player(1).0);

        for _ in 0..25 {
            advance_tick(&mut app, 1);
            app.world_mut().run_system_once(sync_locator_bar).unwrap();
            assert!(take_locator_payloads(&mut app, alice).is_empty());
            assert!(take_locator_payloads(&mut app, bob).is_empty());
        }
    }

    #[test]
    fn sneaking_invisible_dead_hidden_and_spectator_players_do_not_leak_positions() {
        let mut app = locator_app();
        let viewer = spawn_player(&mut app, 1, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        let spectator_viewer = spawn_player(&mut app, 2, DimensionId(0), Vec3::ZERO, Gamemode::Spectator);
        let sees_hidden_viewer = spawn_player(&mut app, 3, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        app.world_mut().entity_mut(sees_hidden_viewer).insert(SeesHidden);
        let target = spawn_player(&mut app, 4, DimensionId(0), Vec3::new(150.0, 64.0, 0.0), Gamemode::Survival);

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let initial = take_locator_payloads(&mut app, viewer);
        assert!(
            initial
                .iter()
                .any(|p| p.group_handle == WaypointId::for_player(4).0 && matches!(p.action, LocatorBarPayloadAction::Add))
        );
        assert!(!initial.iter().any(|p| p.group_handle == WaypointId::for_player(2).0));
        let _ = take_locator_payloads(&mut app, spectator_viewer);
        let _ = take_locator_payloads(&mut app, sees_hidden_viewer);

        // Sneaking hides target from everyone.
        app.world_mut().get_mut::<PlayerFlags>(target).unwrap().sneaking = true;
        let payloads = sync_and_take(&mut app, viewer);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].group_handle, WaypointId::for_player(4).0);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Remove));
        app.world_mut().get_mut::<PlayerFlags>(target).unwrap().sneaking = false;
        let payloads = sync_and_take(&mut app, viewer);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Add));

        // Invisibility effect hides target.
        app.world_mut().get_mut::<Effects>(target).unwrap().set(EffectKind::Invisibility, ActiveEffect::new(0, 200));
        let payloads = sync_and_take(&mut app, viewer);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Remove));
        app.world_mut().get_mut::<Effects>(target).unwrap().remove(EffectKind::Invisibility);
        let payloads = sync_and_take(&mut app, viewer);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Add));

        // Direct invisible flag hides target.
        app.world_mut().get_mut::<PlayerFlags>(target).unwrap().invisible = true;
        assert!(matches!(sync_and_take(&mut app, viewer)[0].action, LocatorBarPayloadAction::Remove));
        app.world_mut().get_mut::<PlayerFlags>(target).unwrap().invisible = false;
        assert!(matches!(sync_and_take(&mut app, viewer)[0].action, LocatorBarPayloadAction::Add));

        // Death hides target and respawn shows target again.
        app.world_mut().entity_mut(target).insert(Dead);
        assert!(matches!(sync_and_take(&mut app, viewer)[0].action, LocatorBarPayloadAction::Remove));
        app.world_mut().entity_mut(target).remove::<Dead>();
        assert!(matches!(sync_and_take(&mut app, viewer)[0].action, LocatorBarPayloadAction::Add));

        // Hidden hides from normal and spectator viewers, but not SeesHidden.
        let _ = take_locator_payloads(&mut app, spectator_viewer);
        let _ = take_locator_payloads(&mut app, sees_hidden_viewer);
        app.world_mut().entity_mut(target).insert(Hidden);
        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        assert!(matches!(take_locator_payloads(&mut app, viewer)[0].action, LocatorBarPayloadAction::Remove));
        assert!(matches!(take_locator_payloads(&mut app, spectator_viewer)[0].action, LocatorBarPayloadAction::Remove));
        assert!(take_locator_payloads(&mut app, sees_hidden_viewer).is_empty());
        app.world_mut().entity_mut(target).remove::<Hidden>();
        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let _ = take_locator_payloads(&mut app, viewer);
        let _ = take_locator_payloads(&mut app, spectator_viewer);
        let _ = take_locator_payloads(&mut app, sees_hidden_viewer);

        // Spectator target is hidden from Survival, still visible to Spectator and SeesHidden.
        *app.world_mut().get_mut::<Gamemode>(target).unwrap() = Gamemode::Spectator;
        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        assert!(matches!(take_locator_payloads(&mut app, viewer)[0].action, LocatorBarPayloadAction::Remove));
        assert!(take_locator_payloads(&mut app, spectator_viewer).is_empty());
        assert!(take_locator_payloads(&mut app, sees_hidden_viewer).is_empty());
    }

    #[test]
    fn switching_dimensions_removes_old_waypoints_and_adds_new_ones() {
        let mut app = locator_app();
        let alice = spawn_player(&mut app, 1, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        let bob = spawn_player(&mut app, 2, DimensionId(0), Vec3::new(100.0, 64.0, 0.0), Gamemode::Survival);
        let charlie = spawn_player(&mut app, 3, DimensionId(1), Vec3::new(50.0, 64.0, 0.0), Gamemode::Survival);

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let to_alice = take_locator_payloads(&mut app, alice);
        assert_eq!(to_alice.len(), 1);
        assert_eq!(to_alice[0].group_handle, WaypointId::for_player(2).0);
        let _ = take_locator_payloads(&mut app, bob);
        assert!(take_locator_payloads(&mut app, charlie).is_empty());

        // Alice moves to Nether (dimension 1).
        *app.world_mut().get_mut::<DimensionId>(alice).unwrap() = DimensionId(1);
        app.world_mut().run_system_once(sync_locator_bar).unwrap();

        let to_alice = take_locator_payloads(&mut app, alice);
        assert!(
            to_alice
                .iter()
                .any(|p| p.group_handle == WaypointId::for_player(2).0 && matches!(p.action, LocatorBarPayloadAction::Remove))
        );
        assert!(
            to_alice
                .iter()
                .any(|p| p.group_handle == WaypointId::for_player(3).0 && matches!(p.action, LocatorBarPayloadAction::Add))
        );

        let to_bob = take_locator_payloads(&mut app, bob);
        assert_eq!(to_bob.len(), 1);
        assert_eq!(to_bob[0].group_handle, WaypointId::for_player(1).0);
        assert!(matches!(to_bob[0].action, LocatorBarPayloadAction::Remove));

        let to_charlie = take_locator_payloads(&mut app, charlie);
        assert_eq!(to_charlie.len(), 1);
        assert_eq!(to_charlie[0].group_handle, WaypointId::for_player(1).0);
        assert!(matches!(to_charlie[0].action, LocatorBarPayloadAction::Add));
    }

    #[test]
    fn locator_bar_game_rule_toggles_player_waypoints_per_level_without_touching_custom_waypoints() {
        let (mut world, first, second) = two_levels();
        world.insert_resource(ServerState::new());
        world.init_resource::<LocatorBar>();
        world.init_resource::<LocatorBarRules>();
        world.init_resource::<LocatorBarSync>();
        world.init_resource::<bevy_ecs::message::Messages<SessionStateChanged>>();

        let spawn = |world: &mut bevy_ecs::world::World, unique_id: i64, dim: DimensionId, pos: Vec3| {
            let session = Session::new(
                Entity::PLACEHOLDER,
                SessionId {
                    transport: "test",
                    key: Arc::from(unique_id.to_string()),
                    encryption: false,
                },
                LoginConfig {
                    options: LoginOptions::default(),
                    settings: NetworkSettings::default(),
                    encryption: false,
                },
                &NetworkLimitsConfig::default(),
            );
            let entity = world
                .spawn((
                    session,
                    ActorId {
                        unique_id,
                        runtime_id: unique_id as u64,
                    },
                    Transform::at(pos),
                    dim,
                    Gamemode::Survival,
                    PlayerFlags::default(),
                ))
                .id();
            world
                .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
                })
                .unwrap();
            entity
        };

        let a1 = spawn(&mut world, 1, FIRST, Vec3::ZERO);
        let a2 = spawn(&mut world, 2, FIRST, Vec3::new(100.0, 64.0, 0.0));
        let b1 = spawn(&mut world, 3, SECOND, Vec3::ZERO);
        let b2 = spawn(&mut world, 4, SECOND, Vec3::new(100.0, 64.0, 0.0));
        let custom_id = world.resource_mut::<LocatorBar>().add(Waypoint::new(FIRST, Vec3::new(0.0, 64.0, 200.0)));

        let take = |world: &mut bevy_ecs::world::World, entity: Entity| -> Vec<LocatorBarPayload> {
            let mut session = world.get_mut::<Session>(entity).unwrap();
            let packets = session.queued().to_vec();
            session.take_outgoing();
            packets
                .into_iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::LocatorBarPacket(locator) => Some(locator.waypoints),
                    _ => None,
                })
                .flatten()
                .collect()
        };

        world.run_system_once(sync_locator_bar).unwrap();
        let initial_a1 = take(&mut world, a1);
        assert_eq!(initial_a1.len(), 2);
        let _ = take(&mut world, a2);
        assert_eq!(take(&mut world, b1).len(), 1);
        let _ = take(&mut world, b2);

        // Turn locatorbar off in level `first` only.
        world.get_mut::<WorldState>(first).unwrap().set_rule("locatorbar", "false").unwrap();
        world.run_system_once(sync_locator_bar).unwrap();
        let off_a1 = take(&mut world, a1);
        assert_eq!(off_a1.len(), 1);
        assert_eq!(off_a1[0].group_handle, WaypointId::for_player(2).0);
        assert!(matches!(off_a1[0].action, LocatorBarPayloadAction::Remove));
        assert!(!off_a1.iter().any(|p| p.group_handle == custom_id.0));
        assert!(take(&mut world, b1).is_empty());
        assert!(world.get::<WorldState>(second).unwrap().rules.locator_bar);

        // Turn locatorbar back on in level `first`.
        world.get_mut::<WorldState>(first).unwrap().set_rule("locatorbar", "true").unwrap();
        world.run_system_once(sync_locator_bar).unwrap();
        let on_a1 = take(&mut world, a1);
        assert_eq!(on_a1.len(), 1);
        assert_eq!(on_a1[0].group_handle, WaypointId::for_player(2).0);
        assert!(matches!(on_a1[0].action, LocatorBarPayloadAction::Add));
    }

    #[test]
    fn quitting_or_despawning_removes_player_waypoint_and_cleans_up_state() {
        let mut app = locator_app();
        let alice = spawn_player(&mut app, 1, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        let bob = spawn_player(&mut app, 2, DimensionId(0), Vec3::new(100.0, 64.0, 0.0), Gamemode::Survival);
        let charlie = spawn_player(&mut app, 3, DimensionId(0), Vec3::new(0.0, 64.0, 100.0), Gamemode::Survival);

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        assert_eq!(take_locator_payloads(&mut app, alice).len(), 2);
        let _ = take_locator_payloads(&mut app, bob);
        let _ = take_locator_payloads(&mut app, charlie);

        // Bob closes session (same tick as quit, before entity despawn).
        app.world_mut().get_mut::<Session>(bob).unwrap().close(None);
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].group_handle, WaypointId::for_player(2).0);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Remove));
        assert!(!app.world().resource::<LocatorBarSync>().viewers.contains_key(&bob));

        // Charlie is despawned directly.
        app.world_mut().entity_mut(charlie).despawn();
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].group_handle, WaypointId::for_player(3).0);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Remove));
        assert!(!app.world().resource::<LocatorBarSync>().viewers.contains_key(&charlie));
    }

    #[test]
    fn position_updates_are_throttled_thresholded_and_skipped_under_client_authority() {
        let mut app = locator_app();
        let alice = spawn_player(&mut app, 1, DimensionId(0), Vec3::new(0.0, 64.0, 0.0), Gamemode::Survival);
        let bob = spawn_player(&mut app, 2, DimensionId(0), Vec3::new(200.0, 64.0, 0.0), Gamemode::Survival);

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let _ = take_locator_payloads(&mut app, alice);

        // Tiny move below angle threshold sends nothing even after throttle interval.
        advance_tick(&mut app, 15);
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(200.0, 64.0, 2.0);
        assert!(sync_and_take(&mut app, alice).is_empty());

        // Large lateral move (> 4 degrees) sends an Update with POSITION flag only.
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(200.0, 64.0, 30.0);
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert!(matches!(payloads[0].action, LocatorBarPayloadAction::Update));
        assert_eq!(payloads[0].waypoint.update_flag, update_flags::POSITION);

        // Another large move on the very next tick is throttled until interval elapses.
        advance_tick(&mut app, 1);
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(200.0, 64.0, 80.0);
        assert!(sync_and_take(&mut app, alice).is_empty());

        advance_tick(&mut app, 10);
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].waypoint.update_flag, update_flags::POSITION);

        // Entering view range switches to client authority and stops server position updates.
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(10.0, 64.0, 0.0);
        app.world_mut().get_mut::<Viewers>(bob).unwrap().0 = HashSet::from([alice]);
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].waypoint.update_flag, update_flags::CLIENT_POSITION_AUTHORITY);
        assert_eq!(payloads[0].waypoint.client_authority, Some(true));

        advance_tick(&mut app, 20);
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(-20.0, 64.0, 20.0);
        assert!(sync_and_take(&mut app, alice).is_empty());

        // Leaving view range drops client authority and immediately sends the authoritative position.
        app.world_mut().get_mut::<Transform>(bob).unwrap().position = Vec3::new(120.0, 64.0, 0.0);
        app.world_mut().get_mut::<Viewers>(bob).unwrap().0.clear();
        let payloads = sync_and_take(&mut app, alice);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].waypoint.update_flag, update_flags::CLIENT_POSITION_AUTHORITY | update_flags::POSITION);
        assert_eq!(payloads[0].waypoint.client_authority, Some(false));
        assert_eq!(payloads[0].waypoint.world_position.as_ref().unwrap().position, (120.0, 64.0, 0.0));
    }

    #[test]
    fn custom_waypoints_respect_audience_dimension_and_send_only_changed_fields() {
        let mut app = locator_app();
        app.world_mut().resource_mut::<LocatorBarRules>().default_custom_texture_tiers = vec![WaypointTextureTier {
            min_distance: 0.0,
            texture_path: "textures/ui/default_dot".to_owned(),
            icon_size: Vec2::splat(7.0),
        }];
        let alice = spawn_player(&mut app, 1, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        let bob = spawn_player(&mut app, 2, DimensionId(0), Vec3::ZERO, Gamemode::Survival);
        let charlie = spawn_player(&mut app, 3, DimensionId(1), Vec3::ZERO, Gamemode::Survival);
        app.world_mut().resource_mut::<LocatorBarRules>().player_waypoints = false;

        let personal = app
            .world_mut()
            .resource_mut::<LocatorBar>()
            .add(Waypoint::new(DimensionId(0), Vec3::new(30.0, 64.0, 40.0)).for_player(alice).color(WaypointColor::rgb(0, 255, 0)));
        let shared = app.world_mut().resource_mut::<LocatorBar>().add(
            Waypoint::new(DimensionId(0), Vec3::new(-50.0, 64.0, 10.0))
                .for_everyone()
                .icon("textures/ui/custom_pin", Vec2::new(8.0, 8.0)),
        );

        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let to_alice = take_locator_payloads(&mut app, alice);
        let to_bob = take_locator_payloads(&mut app, bob);
        let to_charlie = take_locator_payloads(&mut app, charlie);

        assert_eq!(to_alice.len(), 2);
        assert_eq!(to_bob.len(), 1);
        assert_eq!(to_bob[0].group_handle, shared.0);
        assert_eq!(to_bob[0].waypoint.texture_path.as_deref(), Some("textures/ui/custom_pin"));
        assert_eq!(to_bob[0].waypoint.icon_size, Some((8.0, 8.0)));
        assert!(to_charlie.is_empty());

        // No change sends nothing.
        assert!(sync_and_take(&mut app, alice).is_empty());

        // Update only color on personal waypoint.
        app.world_mut().resource_mut::<LocatorBar>().update(personal, |wp| {
            wp.color = Some(WaypointColor::rgb(0, 0, 255));
        });
        let to_alice = sync_and_take(&mut app, alice);
        assert_eq!(to_alice.len(), 1);
        assert_eq!(to_alice[0].group_handle, personal.0);
        assert!(matches!(to_alice[0].action, LocatorBarPayloadAction::Update));
        assert_eq!(to_alice[0].waypoint.update_flag, update_flags::COLOR);
        assert_eq!(to_alice[0].waypoint.color, Some(WaypointColor::rgb(0, 0, 255).to_argb_i32()));
        assert!(take_locator_payloads(&mut app, bob).is_empty());

        // Remove shared waypoint removes from both Alice and Bob.
        app.world_mut().resource_mut::<LocatorBar>().remove(shared);
        app.world_mut().run_system_once(sync_locator_bar).unwrap();
        let to_alice = take_locator_payloads(&mut app, alice);
        let to_bob = take_locator_payloads(&mut app, bob);
        assert_eq!(to_alice.len(), 1);
        assert_eq!(to_alice[0].group_handle, shared.0);
        assert!(matches!(to_alice[0].action, LocatorBarPayloadAction::Remove));
        assert_eq!(to_bob.len(), 1);
        assert_eq!(to_bob[0].group_handle, shared.0);
        assert!(matches!(to_bob[0].action, LocatorBarPayloadAction::Remove));
    }
}
