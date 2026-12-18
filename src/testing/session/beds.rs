use super::*;
use crate::player::spawn::SpawnPoint;
use crate::world::bed::{BedColor, BedState};
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;

const NIGHT: &str = "/time set 18000";

struct Bedroom {
    client: Client,
    foot: IVec3,
    head: IVec3,
}

fn bedroom() -> Bedroom {
    let mut client = join(TestApp::new());
    let floor = FLOOR_HEIGHT as i32 - 1;
    client.command("/gamemode creative");
    client.step(2);
    client.take_creative("minecraft:bed", 0);
    client.step(2);
    client.select(0);
    client.step(1);
    let foot = IVec3::new(2, floor + 1, 0);
    client.click(IVec3::new(2, floor, 0), UP, 0);
    client.step(3);
    let registry = client.app.world().resource::<crate::registry::block_registry::BlockRegistry>();
    let (_, head) = levels::dimension(client.app.world(), DimensionId(0))
        .and_then(|dimension| dimension.get_block(foot.into(), 0))
        .and_then(|block| BedState::read(registry, block))
        .expect("the bed was placed")
        .halves(foot);
    Bedroom { client, foot, head }
}

fn own_data(client: &Client, since: u64) -> Vec<DataItem<BedrockProtocol>> {
    client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::SetActorDataPacket(data) if data.target_runtime_id.0 == client.runtime_id => Some(data.actor_data.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn sleep_flag(client: &Client, since: u64) -> Option<i8> {
    own_data(client, since).into_iter().rev().find_map(|item| match (item.data_item_id, item.data_item_type) {
        (ActorDataIDs::PlayerFlags, DataItemType::Byte(value)) => Some(value),
        _ => None,
    })
}

fn bed_position(client: &Client, since: u64) -> Option<IVec3> {
    own_data(client, since).into_iter().find_map(|item| match (item.data_item_id, item.data_item_type) {
        (ActorDataIDs::BedPosition, DataItemType::Pos(bed)) => Some(IVec3::new(bed.x, bed.y, bed.z)),
        _ => None,
    })
}

fn translated(client: &Client, since: u64) -> Vec<String> {
    client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::TextPacket(text) => match &text.message_type {
                TextPacketType::TextObject(json) => serde_json::from_str::<serde_json::Value>(json).ok(),
                _ => None,
            },
            _ => None,
        })
        .flat_map(|rawtext| {
            rawtext["rawtext"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["translate"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn woke(client: &Client, since: u64) -> bool {
    client
        .app
        .sent_since(since)
        .any(|packet| matches!(packet, BedrockProtocol::AnimatePacket(animate) if matches!(animate.action, AnimatePacketAction::WakeUp)))
}

fn time(client: &Client) -> i64 {
    levels::default_state(client.app.world()).time
}

#[test]
fn a_bed_used_at_night_puts_the_client_to_sleep_and_sets_the_spawn() {
    let Bedroom { mut client, foot, head } = bedroom();
    client.command(NIGHT);
    client.step(2);
    let since = client.app.tick + 1;
    client.click(foot, UP, 0);
    client.step(2);

    assert_eq!(sleep_flag(&client, since), Some(2));
    assert_eq!(bed_position(&client, since), Some(head));
    assert!(translated(&client, since).contains(&"tile.bed.respawnSet".to_owned()));
    assert!(client.app.sent_since(since).any(|packet| matches!(packet, BedrockProtocol::SetSpawnPositionPacket(_))));
    let spawn = client.app.world().get::<SpawnPoint>(client.app.session).copied().expect("the bed is the spawn");
    assert_eq!((spawn.dimension, spawn.position), (DimensionId(0), head));
}

#[test]
fn leaving_the_bed_wakes_the_client_beside_it() {
    let Bedroom { mut client, foot, head } = bedroom();
    client.command(NIGHT);
    client.step(2);
    client.click(foot, UP, 0);
    client.step(2);
    let since = client.app.tick + 1;
    client.action(PlayerActionType::StopSleeping, IVec3::ZERO, -1);
    client.step(2);

    assert!(woke(&client, since));
    assert_eq!(sleep_flag(&client, since), Some(0));
    let feet = client.app.world().get::<crate::entity::components::transform::Transform>(client.app.session).unwrap().position - Vec3::Y * EYE_HEIGHT;
    let cell = feet.floor().as_ivec3();
    assert!(cell != foot && cell != head && (cell - head).abs().max_element() <= 2, "woke at {feet}");
}

#[test]
fn a_monster_whose_body_reaches_the_watched_area_keeps_a_survival_player_awake() {
    let Bedroom { mut client, foot, head } = bedroom();
    client.command("/difficulty normal");
    client.command("/gamemode survival");
    client.command(NIGHT);
    client.command(&format!("/summon minecraft:zombie {} {} {}", head.x as f32 + 8.2, head.y, head.z as f32 + 0.5));
    client.step(2);
    let since = client.app.tick + 1;
    client.click(foot, UP, 0);
    client.step(2);

    assert!(translated(&client, since).contains(&"tile.bed.notSafe".to_owned()));
    assert_ne!(sleep_flag(&client, since), Some(2));
}

#[test]
fn a_waterlogged_bed_quietly_refuses_sleep_unless_the_player_breathes_water() {
    let Bedroom { mut client, foot, head } = bedroom();
    let registry = client.app.world().resource::<crate::registry::block_registry::BlockRegistry>();
    let water = registry.get_block_id("minecraft:water").expect("water exists");
    levels::dimension_mut(client.app.app.world_mut(), DimensionId(0)).unwrap().set_block(head.into(), 1, water);
    client.command(NIGHT);
    client.step(2);
    let since = client.app.tick + 1;
    client.click(foot, UP, 0);
    client.step(2);
    assert!(translated(&client, since).is_empty());
    assert_ne!(sleep_flag(&client, since), Some(2));

    client.command("/effect @s water_breathing 60");
    client.step(2);
    let since = client.app.tick + 1;
    client.click(foot, UP, 0);
    client.step(2);
    assert_eq!(sleep_flag(&client, since), Some(2));
}

#[test]
fn a_bed_refuses_sleep_by_day_but_still_sets_the_spawn() {
    let Bedroom { mut client, foot, head } = bedroom();
    client.command("/time set 6000");
    client.step(2);
    let since = client.app.tick + 1;
    client.click(foot, UP, 0);
    client.step(2);

    assert_eq!(translated(&client, since), vec!["tile.bed.respawnSet".to_owned(), "tile.bed.noSleep".to_owned()]);
    assert_ne!(sleep_flag(&client, since), Some(2));
    assert_eq!(client.app.world().get::<SpawnPoint>(client.app.session).map(|spawn| spawn.position), Some(head));
}

#[test]
fn sleeping_through_the_night_skips_to_morning_and_wakes_the_sleeper() {
    let Bedroom { mut client, foot, .. } = bedroom();
    client.command(NIGHT);
    client.step(2);
    client.click(foot, UP, 0);
    client.step(2);
    let since = client.app.tick + 1;
    client.step(60);
    assert!(!woke(&client, since), "woke before sleeping long enough");
    client.step(50);

    assert!(woke(&client, since));
    assert!(time(&client) < 200, "the time is {}", time(&client));
    assert!(client.app.sent_since(since).any(|packet| matches!(packet, BedrockProtocol::LevelEventGenericPacket(_))));
}

#[test]
fn sleeping_through_a_peaceful_night_wakes_the_player_fully_healed() {
    let Bedroom { mut client, foot, .. } = bedroom();
    client.command("/difficulty peaceful");
    client.command(NIGHT);
    client.step(2);
    client.click(foot, UP, 0);
    client.step(2);
    let session = client.app.session;
    client.app.app.world_mut().get_mut::<crate::player::health::Health>(session).unwrap().set_current(2.0);
    let since = client.app.tick + 1;
    client.step(110);

    assert!(woke(&client, since));
    let health = client.app.world().get::<crate::player::health::Health>(session).unwrap();
    assert_eq!(health.current(), health.max());
}

#[test]
fn sleeping_through_a_storm_clears_the_sky() {
    let Bedroom { mut client, foot, .. } = bedroom();
    client.command("/weather thunder");
    client.command(NIGHT);
    client.step(2);
    client.click(foot, UP, 0);
    client.step(115);

    let weather = levels::default_state(client.app.world()).weather;
    assert!(!weather.is_active());
    assert!(weather.rain_time >= 12000);
}

#[test]
fn respawning_without_the_bed_clears_the_spawn_and_says_the_bed_was_missing() {
    let Bedroom { mut client, foot, head } = bedroom();
    client.command(NIGHT);
    client.step(2);
    client.click(foot, UP, 0);
    client.step(2);
    client.action(PlayerActionType::StopSleeping, IVec3::ZERO, -1);
    client.step(2);
    let air = client.app.world().resource::<crate::registry::block_registry::BlockRegistry>().air();
    for half in [foot, head] {
        let mut dimension = levels::dimension_mut(client.app.app.world_mut(), DimensionId(0)).unwrap();
        dimension.set_block(half.into(), 0, air);
    }
    client.command("/kill @s");
    client.step(5);
    let since = client.app.tick + 1;
    client.respawn();
    client.step(5);

    assert!(translated(&client, since).contains(&"tile.bed.notValid".to_owned()));
    assert!(client.app.world().get::<SpawnPoint>(client.app.session).is_none());
    assert!(
        client
            .app
            .sent_since(since)
            .any(|packet| matches!(packet, BedrockProtocol::SetSpawnPositionPacket(spawn) if spawn.block_position.x == i32::MIN))
    );
}

#[test]
fn a_placed_bed_takes_the_colour_of_its_item_on_both_halves() {
    let Bedroom { client, foot, head } = bedroom();
    for half in [foot, head] {
        let entity = crate::level::block_entity::block_entity_at(client.app.world(), DimensionId(0), half).expect("each half has a block entity");
        assert_eq!(client.app.world().get::<BedColor>(entity), Some(&BedColor(0)));
    }
}
