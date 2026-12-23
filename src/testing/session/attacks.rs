use super::*;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::player::Player;
use crate::player::combat::AttackCooldown;
use crate::player::health::Health;
use crate::player::interaction::{AttackAttempt, AttackRejectReason, AttackRejected, AttackRequest};
use crate::server::ServerState;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, On, With, Without};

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
    let player = client.app.session;
    let world = client.app.app.world_mut();
    let eye = world.get::<Transform>(player).expect("player").position;
    let mut transform = world.get_mut::<Transform>(zombie).expect("zombie");
    transform.position = Vec3::new(eye.x, FLOOR_HEIGHT as f32, eye.z + distance);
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
