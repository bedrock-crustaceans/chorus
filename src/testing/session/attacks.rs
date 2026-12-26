use super::*;
use crate::actor::query::Actor;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::SessionLatency;
use crate::player::combat::AttackCooldown;
use crate::player::health::Health;
use crate::player::interaction::{AttackAim, AttackAttempt, AttackRejectReason, AttackRejected, AttackRequest};
use crate::player::movement::AuthoritativeMovement;
use crate::player::server_auth::ServerAuthConfig;
use crate::player::{Player, TeleportOptions};
use crate::server::ServerState;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, On, ResMut, Resource, With, Without};
use glam::Vec2;
use std::time::Duration;

fn duel(distance: f32) -> (Client, Entity) {
    let mut client = join(TestApp::new());
    client.command("/gamemode survival");
    client.step(3);
    let player = client.app.session;
    let eye = client.app.world().get::<Transform>(player).expect("player").position;
    client.command(&format!("/summon minecraft:zombie {} {} {}", eye.x, FLOOR_HEIGHT, eye.z + distance));
    client.step(2);
    let world = client.app.app.world_mut();
    let zombie = world.query_filtered::<Entity, (With<Health>, Without<Player>)>().single(world).expect("one zombie");
    let sword = world.resource::<ItemRegistry>().get("minecraft:iron_sword").expect("sword");
    let stack = ItemStack {
        id: sword,
        count: 1,
        ..ItemStack::air()
    };
    world.get_mut::<PlayerInventory>(player).expect("inventory").main_mut().set(0, stack);
    client.select(0);
    client.step(1);
    place(&mut client, zombie, distance);
    (client, zombie)
}

fn place(client: &mut Client, zombie: Entity, distance: f32) {
    place_beside(client, zombie, 0.0, distance);
}

fn place_beside(client: &mut Client, zombie: Entity, side: f32, distance: f32) {
    let player = client.app.session;
    let world = client.app.app.world_mut();
    let eye = world.get::<Transform>(player).expect("player").position;
    let mut transform = world.get_mut::<Transform>(zombie).expect("zombie");
    transform.position = Vec3::new(eye.x + side, FLOOR_HEIGHT as f32, eye.z + distance);
    transform.velocity = Vec3::ZERO;
}

fn attack(client: &mut Client, zombie: Entity) {
    let player = client.app.session;
    let world = client.app.app.world_mut();
    let target_runtime_id = world.get::<ActorId>(zombie).expect("zombie id").runtime_id;
    let click_position = world.get::<Transform>(player).expect("player").position;
    world.write_message(AttackRequest {
        entity: player,
        target_runtime_id,
        click_position,
        sequence: 1,
    });
    client.step(1);
}

fn health(client: &Client, entity: Entity) -> f32 {
    client.app.world().get::<Health>(entity).expect("health").current()
}

fn held(client: &Client) -> ItemStack {
    client.app.world().get::<PlayerInventory>(client.app.session).expect("inventory").held_item().clone()
}

fn cooldown_ready(client: &Client) -> bool {
    let tick = client.app.world().resource::<ServerState>().tick();
    client.app.world().get::<AttackCooldown>(client.app.session).expect("cooldown").ready(tick)
}

fn rejections(client: &Client) -> Vec<AttackRejectReason> {
    let messages = client.app.world().resource::<Messages<AttackRejected>>();
    messages.iter_current_update_messages().map(|rejected| rejected.reason).collect()
}

#[test]
fn an_allowed_attack_hurts_the_target_wears_the_weapon_and_starts_the_cooldown() {
    let (mut client, zombie) = duel(2.0);
    let (before, sword) = (health(&client, zombie), held(&client));
    attack(&mut client, zombie);
    assert!(health(&client, zombie) < before);
    assert_ne!(held(&client), sword);
    assert!(!cooldown_ready(&client));
    assert!(rejections(&client).is_empty());
}

#[test]
fn a_cancelled_attack_has_no_side_effects() {
    let (mut client, zombie) = duel(2.0);
    client.app.app.world_mut().add_observer(|mut attempt: On<AttackAttempt>| attempt.cancel());
    let (before, sword) = (health(&client, zombie), held(&client));
    let since = client.app.tick + 1;
    attack(&mut client, zombie);
    assert_eq!(health(&client, zombie), before);
    assert_eq!(held(&client), sword);
    assert!(cooldown_ready(&client));
    assert!(rejections(&client).is_empty());
    assert!(!client.app.sent_since(since).any(|packet| matches!(packet, BedrockProtocol::SetActorMotionPacket(_))));
}

#[test]
fn an_attack_beyond_the_combat_reach_is_reported() {
    let (mut client, zombie) = duel(2.0);
    place(&mut client, zombie, 5.0);
    let before = health(&client, zombie);
    attack(&mut client, zombie);
    assert_eq!(rejections(&client), [AttackRejectReason::OutOfReach]);
    assert_eq!(health(&client, zombie), before);
}

#[test]
fn an_attack_during_the_cooldown_is_reported() {
    let (mut client, zombie) = duel(2.0);
    attack(&mut client, zombie);
    let after_first = health(&client, zombie);
    place(&mut client, zombie, 2.0);
    attack(&mut client, zombie);
    assert_eq!(rejections(&client), [AttackRejectReason::Cooldown]);
    assert_eq!(health(&client, zombie), after_first);
}

#[derive(Resource, Default)]
struct Aims(Vec<AttackAim>);

const RUN: f32 = 0.28;

fn with_ping(client: &mut Client, millis: u64) {
    let player = client.app.session;
    let round_trip = Some(Duration::from_millis(millis));
    client.app.app.world_mut().entity_mut(player).insert(SessionLatency { round_trip });
    client.app.app.init_resource::<Aims>();
    client.app.app.world_mut().add_observer(|attempt: On<AttackAttempt>, mut aims: ResMut<Aims>| aims.0.extend(attempt.aim));
}

fn flee(client: &mut Client, zombie: Entity, ticks: usize) {
    for tick in 0..ticks {
        place(client, zombie, 3.0 + RUN * tick as f32);
        client.step(1);
    }
}

fn strafe(client: &mut Client, zombie: Entity, ticks: usize) {
    for tick in 0..ticks {
        place_beside(client, zombie, RUN * tick as f32, 2.5);
        client.step(1);
    }
}

fn point(client: &mut Client, interact_yaw: f32, look_yaw: f32) {
    let player = client.app.session;
    let world = client.app.app.world_mut();
    world.get_mut::<Transform>(player).expect("player").rotation = Vec2::new(0.0, look_yaw);
    world.get_mut::<AuthoritativeMovement>(player).expect("movement").interact_rotation = Some(Vec2::new(0.0, interact_yaw));
}

#[test]
fn a_fleeing_target_is_hit_where_a_high_ping_attacker_saw_it() {
    for (millis, ticks) in [(200, 9), (400, 12)] {
        let (mut client, zombie) = duel(2.0);
        with_ping(&mut client, millis);
        flee(&mut client, zombie, ticks);
        let before = health(&client, zombie);
        attack(&mut client, zombie);
        assert!(rejections(&client).is_empty(), "{millis} ms: {:?}", rejections(&client));
        assert!(health(&client, zombie) < before);
        let aim = client.app.world().resource::<Aims>().0[0];
        assert!(aim.current_distance > 4.0 && aim.distance < 4.0, "{aim}");
    }
}

#[test]
fn a_fleeing_target_is_out_of_reach_without_enough_ping_or_with_rewind_off() {
    for (millis, max_rewind_ticks) in [(0, 8), (200, 0)] {
        let (mut client, zombie) = duel(2.0);
        with_ping(&mut client, millis);
        client.app.app.world_mut().resource_mut::<ServerAuthConfig>().max_rewind_ticks = max_rewind_ticks;
        flee(&mut client, zombie, 9);
        attack(&mut client, zombie);
        assert_eq!(rejections(&client), [AttackRejectReason::OutOfReach], "{millis} ms");
    }
}

#[test]
fn a_strafing_target_is_hit_where_a_high_ping_attacker_saw_it() {
    for (millis, expected) in [(0, vec![AttackRejectReason::OutOfView]), (200, vec![])] {
        let (mut client, zombie) = duel(2.0);
        with_ping(&mut client, millis);
        strafe(&mut client, zombie, 9);
        attack(&mut client, zombie);
        assert_eq!(rejections(&client), expected, "{millis} ms");
    }
}

#[test]
fn a_teleported_target_cannot_be_hit_where_it_was() {
    let (mut client, zombie) = duel(2.0);
    with_ping(&mut client, 200);
    client.step(8);
    let world = client.app.app.world_mut();
    let mut actors = world.query::<Actor>();
    let mut actor = actors.get_mut(world, zombie).expect("zombie");
    let feet = actor.transform.position + Vec3::new(0.0, 0.0, 12.0);
    actor.teleport(feet, TeleportOptions::default());
    client.step(1);
    attack(&mut client, zombie);
    assert_eq!(rejections(&client), [AttackRejectReason::OutOfRange]);
}

#[test]
fn an_aim_well_beside_the_target_is_rejected() {
    for (yaw, expected) in [(15.0, vec![]), (45.0, vec![AttackRejectReason::OutOfView])] {
        let (mut client, zombie) = duel(3.0);
        point(&mut client, yaw, yaw);
        attack(&mut client, zombie);
        assert_eq!(rejections(&client), expected, "yaw {yaw}");
    }
}

#[test]
fn strict_aim_rejects_what_the_view_angle_would_forgive() {
    let (mut client, zombie) = duel(3.0);
    let mut config = client.app.app.world_mut().resource_mut::<ServerAuthConfig>();
    config.strict_aim = true;
    config.strict_aim_margin = 0.1;
    point(&mut client, 15.0, 15.0);
    attack(&mut client, zombie);
    assert_eq!(rejections(&client), [AttackRejectReason::OutOfView]);
}

#[test]
fn a_touch_is_aimed_where_the_finger_points_and_not_where_the_player_looks() {
    for (interact_yaw, look_yaw, expected) in [(0.0, 60.0, vec![]), (60.0, 0.0, vec![AttackRejectReason::OutOfView])] {
        let (mut client, zombie) = duel(2.0);
        point(&mut client, interact_yaw, look_yaw);
        attack(&mut client, zombie);
        assert_eq!(rejections(&client), expected);
    }
}
