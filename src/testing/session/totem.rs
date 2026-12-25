use super::*;
use crate::player::effect::{EffectKind, Effects};
use crate::player::health::{ActorDying, DamageIds, DamageRequest, DamageSource, Dead, Health};
use bedrock::protocol::v975::enums::ActorEvent;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{ResMut, Resource};

const TOTEM: &str = "minecraft:totem_of_undying";

#[derive(Resource, Default)]
struct Deaths(usize);

fn holder(main: bool, offhand: bool) -> Client {
    let mut client = join(TestApp::new());
    client.command("/gamemode survival");
    client.step(3);
    client.select(0);
    client.step(1);
    client.app.app.init_resource::<Deaths>().add_observer(|_: On<ActorDying>, mut deaths: ResMut<Deaths>| deaths.0 += 1);
    let session = client.app.session;
    let world = client.app.app.world_mut();
    let id = world.resource::<ItemRegistry>().get(TOTEM).expect("totem");
    let totem = ItemStack { id, count: 1, ..ItemStack::air() };
    let mut inventory = world.get_mut::<PlayerInventory>(session).expect("inventory");
    if main {
        inventory.main_mut().set(0, totem.clone());
    }
    if offhand {
        inventory.offhand_mut().set(0, totem);
    }
    client.step(2);
    client
}

fn hurt(client: &mut Client, source: DamageSource) -> u64 {
    let since = client.app.tick + 1;
    let session = client.app.session;
    let world = client.app.app.world_mut();
    let id = world.resource_mut::<DamageIds>().allocate();
    world.write_message(DamageRequest::new(id, session, 1000.0, source));
    client.step(3);
    since
}

fn totems(client: &Client) -> (bool, bool) {
    let inventory = client.app.world().get::<PlayerInventory>(client.app.session).expect("inventory");
    (!inventory.held_item().is_empty(), inventory.offhand().get(0).is_some_and(|stack| !stack.is_empty()))
}

fn dead(client: &Client) -> bool {
    client.app.world().get::<Dead>(client.app.session).is_some()
}

fn deaths(client: &Client) -> usize {
    client.app.world().resource::<Deaths>().0
}

#[test]
fn a_totem_in_either_hand_saves_its_holder() {
    for (main, offhand) in [(true, false), (false, true)] {
        let mut client = holder(main, offhand);
        let since = hurt(&mut client, DamageSource::Generic);
        assert!(!dead(&client));
        assert_eq!(deaths(&client), 0);
        assert_eq!(totems(&client), (false, false));

        let world = client.app.world();
        let health = world.get::<Health>(client.app.session).expect("health");
        assert!(health.current() <= 2.0, "one health and at most one tick of regeneration");
        assert_eq!(health.absorption(), 8.0);
        let effects = world.get::<Effects>(client.app.session).expect("effects");
        assert_eq!(effects.iter().count(), 3);
        assert_eq!(effects.get(EffectKind::Regeneration).map(|effect| effect.amplifier), Some(1));
        assert!(effects.get(EffectKind::FireResistance).is_some());

        let shown = client.app.sent_since(since).any(|packet| {
            matches!(packet, BedrockProtocol::ActorEventPacket(packet)
                if matches!(packet.event_id, ActorEvent::TalismanActivate) && packet.target_runtime_id.0 == client.runtime_id)
        });
        assert!(shown);
    }
}

#[test]
fn the_offhand_totem_goes_first_and_each_saves_once() {
    let mut client = holder(true, true);
    hurt(&mut client, DamageSource::Generic);
    assert_eq!(totems(&client), (true, false));
    client.step(20);
    hurt(&mut client, DamageSource::Generic);
    assert_eq!(totems(&client), (false, false));
    assert!(!dead(&client));
    client.step(20);
    hurt(&mut client, DamageSource::Generic);
    assert!(dead(&client));
    assert_eq!(deaths(&client), 1);
}

#[test]
fn the_void_and_kill_ignore_totems() {
    for source in [DamageSource::Void, DamageSource::Kill] {
        let mut client = holder(true, true);
        hurt(&mut client, source);
        assert!(dead(&client));
        assert_eq!(deaths(&client), 1);
    }
}
