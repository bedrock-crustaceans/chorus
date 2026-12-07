use super::*;
use crate::level::{DimensionId, Level};
use crate::player::health::Health;
use crate::world::explosion::{Explosion, ExplosionRequest};
use bevy_ecs::prelude::On;

const DIMENSION: DimensionId = DimensionId(0);

fn survival() -> Client {
    let mut client = join(TestApp::new());
    client.command("/gamemode survival");
    client.step(3);
    client
}

fn explode(client: &mut Client, request: ExplosionRequest) -> u64 {
    let since = client.app.tick + 1;
    client.app.app.world_mut().write_message(request);
    client.step(2);
    since
}

fn is_block(client: &Client, cell: IVec3, name: &str) -> bool {
    let block = client.app.world().resource::<Level>().get_block(DIMENSION, cell.into(), 0);
    block == client.app.world().resource::<crate::registry::block_registry::BlockRegistry>().get_block_id(name)
}

fn health(client: &Client) -> f32 {
    client.app.world().get::<Health>(client.app.session).expect("player health").current()
}

fn near_player(client: &Client) -> Vec3 {
    let spawn = client.app.world().resource::<Level>().spawn;
    Vec3::new(spawn.x as f32 + 2.5, FLOOR_HEIGHT as f32, spawn.z as f32 + 0.5)
}

#[test]
fn an_explosion_breaks_blocks_hurts_the_player_and_tells_the_client() {
    let mut client = survival();
    let before = health(&client);
    let center = near_player(&client);
    let since = explode(&mut client, ExplosionRequest::new(DIMENSION, center, 4.0));
    let below = center.floor().as_ivec3() - IVec3::Y;
    assert!(is_block(&client, below, "minecraft:air"));
    assert!(health(&client) < before, "health stayed at {before}");
    let sent: Vec<&BedrockProtocol> = client.app.sent_since(since).collect();
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, BedrockProtocol::LevelSoundEventPacket(sound) if sound.event_name == "explode" && sound.data == -1))
    );
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, BedrockProtocol::LevelEventPacket(event) if event.event_id == 2025 && event.data == 4))
    );
    assert!(sent.iter().any(|packet| matches!(packet, BedrockProtocol::LevelEventGenericPacket(_))));
    assert!(sent.iter().any(|packet| matches!(packet, BedrockProtocol::SetActorMotionPacket(_))));
}

#[test]
fn a_cancelled_explosion_changes_nothing() {
    let mut client = survival();
    client.app.app.world_mut().add_observer(|mut explosion: On<Explosion>| explosion.cancel());
    let before = health(&client);
    let center = near_player(&client);
    let since = explode(&mut client, ExplosionRequest::new(DIMENSION, center, 4.0));
    assert!(is_block(&client, center.floor().as_ivec3() - IVec3::Y, "minecraft:stone"));
    assert_eq!(health(&client), before);
    assert!(
        !client
            .app
            .sent_since(since)
            .any(|packet| matches!(packet, BedrockProtocol::LevelSoundEventPacket(sound) if sound.event_name == "explode"))
    );
}

#[test]
fn plugins_can_keep_blocks_and_spare_actors() {
    let mut client = survival();
    let center = near_player(&client);
    let kept = center.floor().as_ivec3() - IVec3::Y;
    client.app.app.world_mut().add_observer(move |mut explosion: On<Explosion>| {
        explosion.blocks.retain(|cell| *cell != kept);
        explosion.victims.clear();
    });
    let before = health(&client);
    explode(&mut client, ExplosionRequest::new(DIMENSION, center, 4.0));
    assert!(is_block(&client, kept, "minecraft:stone"));
    assert!(is_block(&client, kept + IVec3::X, "minecraft:air"));
    assert_eq!(health(&client), before);
}

mod tnt {
    use super::*;
    use crate::entity::components::transform::Transform;
    use crate::server::ServerState;
    use crate::world::tnt::{PrimedTnt, PrimedTntSpawn, TntOwner, spawn_primed_tnt};
    use bevy_ecs::prelude::{Commands, Entity, ResMut};
    use bevy_ecs::system::RunSystemOnce;

    fn set_block(client: &mut Client, cell: IVec3, name: &str) {
        let world = client.app.app.world_mut();
        let block = world.resource::<crate::registry::block_registry::BlockRegistry>().get_block_id(name).expect(name);
        world.resource_mut::<Level>().dimension_mut(DIMENSION).expect("overworld").set_block(cell.into(), 0, block);
    }

    fn give(client: &mut Client, name: &str) {
        let world = client.app.app.world_mut();
        let id = world.resource::<ItemRegistry>().get(name).expect(name);
        let session = client.app.session;
        let stack = ItemStack { id, count: 1, ..ItemStack::air() };
        world.get_mut::<PlayerInventory>(session).expect("inventory").main_mut().set(0, stack);
    }

    fn spawn(client: &mut Client, spawn: PrimedTntSpawn) -> Entity {
        client
            .app
            .app
            .world_mut()
            .run_system_once(move |mut commands: Commands, mut server_state: ResMut<ServerState>| spawn_primed_tnt(&mut commands, &mut server_state, spawn))
            .expect("spawns")
    }

    fn primed(client: &mut Client) -> Vec<(Entity, Option<Entity>)> {
        let world = client.app.app.world_mut();
        let mut query = world.query::<(Entity, &PrimedTnt, Option<&TntOwner>)>();
        query.iter(world).map(|(entity, _, owner)| (entity, owner.map(|owner| owner.0))).collect()
    }

    #[test]
    fn a_plugin_spawned_primed_tnt_flies_counts_down_and_explodes() {
        let mut client = survival();
        let feet = near_player(&client);
        let before = health(&client);
        let since = client.app.tick + 1;
        let owner = client.app.session;
        let tnt = spawn(&mut client, PrimedTntSpawn::new(DIMENSION, feet).fuse(20).owner(Some(owner)));
        client.step(3);
        let height = client.app.world().get::<Transform>(tnt).expect("still primed").position.y;
        assert!(height > feet.y, "the spawn hop lifts the tnt, got {height}");
        let sent: Vec<&BedrockProtocol> = client.app.sent_since(since).collect();
        assert!(
            sent.iter()
                .any(|packet| matches!(packet, BedrockProtocol::AddActorPacket(add) if add.actor_type == "minecraft:tnt" && (add.position.1 - feet.y - 0.49).abs() < 0.05))
        );
        assert!(sent.iter().any(|packet| matches!(packet, BedrockProtocol::SetActorDataPacket(data) if data.actor_data.iter().any(|item| matches!(item.data_item_id, bedrock::protocol::v924::enums::ActorDataIDs::FuseTime)))));
        client.step(25);
        assert!(client.app.world().get_entity(tnt).is_err(), "the tnt is gone after its fuse");
        assert!(is_block(&client, feet.floor().as_ivec3() - IVec3::Y, "minecraft:air"));
        assert!(health(&client) < before);
    }

    #[test]
    fn flint_and_steel_primes_a_tnt_block_for_the_player() {
        let mut client = join(TestApp::new());
        client.command("/gamemode creative");
        client.step(3);
        let cell = near_player(&client).floor().as_ivec3() + IVec3::X;
        set_block(&mut client, cell, "minecraft:tnt");
        give(&mut client, "minecraft:flint_and_steel");
        client.select(0);
        client.step(1);
        let since = client.app.tick + 1;
        client.click(cell, UP, 0);
        client.step(3);
        assert!(is_block(&client, cell, "minecraft:air"));
        let session = client.app.session;
        assert_eq!(primed(&mut client).iter().map(|(_, owner)| *owner).collect::<Vec<_>>(), vec![Some(session)]);
        assert!(
            client
                .app
                .sent_since(since)
                .any(|packet| matches!(packet, BedrockProtocol::LevelEventPacket(event) if event.event_id == 1005))
        );
    }

    #[test]
    fn an_explosion_primes_nearby_tnt_blocks() {
        let mut client = survival();
        let feet = near_player(&client) + Vec3::new(3.0, 0.0, 0.0);
        let cell = feet.floor().as_ivec3() + IVec3::X;
        set_block(&mut client, cell, "minecraft:tnt");
        let owner = client.app.session;
        spawn(&mut client, PrimedTntSpawn::new(DIMENSION, feet).fuse(0).owner(Some(owner)));
        client.step(3);
        assert!(is_block(&client, cell, "minecraft:air"));
        assert_eq!(primed(&mut client).iter().map(|(_, owner)| *owner).collect::<Vec<_>>(), vec![Some(owner)]);
    }
}

mod fireball {
    use super::*;
    use crate::actor::projectile::{Projectile, ProjectileBlast, Projectiles, launch_fireball};
    use crate::entity::components::transform::Transform;
    use crate::player::interaction::PlayerAttacked;
    use crate::server::ServerState;
    use bevy_ecs::prelude::{Commands, Entity, Res, ResMut};
    use bevy_ecs::system::RunSystemOnce;

    fn launch(client: &mut Client, eye: Vec3, direction: Vec3, speed: f32) -> Entity {
        let owner = client.app.session;
        client
            .app
            .app
            .world_mut()
            .run_system_once(move |mut commands: Commands, mut server_state: ResMut<ServerState>, projectiles: Res<Projectiles>| {
                launch_fireball(
                    &mut commands,
                    &mut server_state,
                    &projectiles,
                    (owner, eye, DIMENSION),
                    direction,
                    speed,
                    ProjectileBlast {
                        power: 1.0,
                        damage_scaling: 1.0,
                        knockback_scaling: 1.0,
                    },
                )
            })
            .expect("launches")
    }

    #[test]
    fn a_fireball_flies_straight_and_explodes_on_impact() {
        let mut client = survival();
        let spawn = client.app.world().resource::<Level>().spawn;
        let floor = FLOOR_HEIGHT as i32 - 1;
        let target = IVec3::new(spawn.x + 6, floor, spawn.z);
        let dirt = client
            .app
            .world()
            .resource::<crate::registry::block_registry::BlockRegistry>()
            .get_block_id("minecraft:dirt")
            .expect("dirt");
        {
            let mut level = client.app.app.world_mut().resource_mut::<Level>();
            let dimension = level.dimension_mut(DIMENSION).expect("overworld");
            for x in -1..=1 {
                for z in -1..=1 {
                    dimension.set_block((target + IVec3::new(x, 0, z)).into(), 0, dirt);
                }
            }
        }
        let start = target.as_vec3() + Vec3::new(0.5, 4.0, 0.5);
        let since = client.app.tick + 1;
        let fireball = launch(&mut client, start, Vec3::NEG_Y, 0.5);
        client.step(2);
        let position = client.app.world().get::<Transform>(fireball).expect("in flight").position;
        assert!((position.x - start.x).abs() < 1e-4 && position.y < start.y, "flies straight down, got {position}");
        client.step(10);
        assert!(client.app.world().get_entity(fireball).is_err(), "the fireball is gone after impact");
        assert!(!is_block(&client, target, "minecraft:dirt"), "the impact cell is blasted");
        assert!(
            client
                .app
                .sent_since(since)
                .any(|packet| matches!(packet, BedrockProtocol::LevelSoundEventPacket(sound) if sound.event_name == "explode"))
        );
    }

    #[test]
    fn hitting_a_fireball_sends_it_back_along_the_attackers_view() {
        let mut client = survival();
        let player = client.app.session;
        let eye = client.app.world().get::<Transform>(player).expect("player").position;
        let fireball = launch(&mut client, eye + Vec3::new(0.0, 0.0, 6.0), Vec3::NEG_Z, 0.1);
        client.step(1);
        client.app.app.world_mut().get_mut::<Projectile>(fireball).expect("fireball").owner = None;
        client.app.app.world_mut().write_message(PlayerAttacked {
            attacker: player,
            target: fireball,
            spin_attack: false,
        });
        client.step(1);
        let velocity = client.app.world().get::<Transform>(fireball).expect("deflected").velocity;
        assert!((velocity - Vec3::Z).length() < 1e-4, "flies along the view at unit speed, got {velocity}");
        assert_eq!(client.app.world().get::<Projectile>(fireball).expect("fireball").owner, Some(player));
    }
}
