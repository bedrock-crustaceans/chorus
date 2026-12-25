use super::*;
use crate::storage::LevelStorage;
use crate::storage::test_support::*;

fn sample() -> LevelData {
    LevelData {
        name: "world".to_owned(),
        seed: 42,
        spawn: IVec3::new(1, 70, -3),
        start_count: 3,
        generator: None,
        chorus: nbtx::Compound::new(),
        state: WorldState {
            time: 13000,
            world_ticks: 987654,
            daylight_cycle: false,
            difficulty: Difficulty::Hard,
            default_gamemode: 1,
            rules: GameRules {
                random_tick_speed: 7,
                keep_inventory: true,
                do_mob_spawning: false,
                do_mob_loot: false,
                pvp: false,
                show_coordinates: true,
                show_tags: false,
                do_weather_cycle: false,
                natural_regeneration: false,
                recipes_unlock: false,
                players_sleeping_percentage: 35,
                respawn_blocks_explode: false,
                locator_bar: false,
            },
            time_sync_pending: false,
            weather: Weather::from_saved(0.5, 4321, 1.0, 1234),
        },
    }
}

fn with_header(tag: nbtx::Compound) -> Vec<u8> {
    let mut bytes = vec![0; 8];
    bytes.extend(nbtx::to_le_bytes(&nbtx::Value::Compound(tag)).unwrap());
    bytes
}

#[test]
fn level_data_round_trips() {
    let data = sample();
    let decoded = decode_level_data(&encode_level_data(None, &data).unwrap()).unwrap();
    assert_eq!(decoded.name, data.name);
    assert_eq!(decoded.seed, data.seed);
    assert_eq!(decoded.spawn, data.spawn);
    assert_eq!(decoded.start_count, data.start_count);
    assert_eq!(decoded.state, data.state);
}

#[test]
fn rules_changed_through_commands_survive_a_save() {
    let mut data = LevelData {
        spawn: IVec3::new(-20, 64, 8),
        ..sample()
    };
    data.state.set_rule("keepinventory", "false").unwrap();
    data.state.set_rule("randomtickspeed", "0").unwrap();
    data.state.set_rule("dodaylightcycle", "true").unwrap();
    data.state.difficulty = Difficulty::Peaceful;
    data.state.default_gamemode = 2;
    let decoded = decode_level_data(&encode_level_data(None, &data).unwrap()).unwrap();
    assert_eq!(decoded.spawn, data.spawn);
    assert_eq!(decoded.state.rule("keepinventory"), Some(crate::world_state::RuleValue::Bool(false)));
    assert_eq!(decoded.state.rule("randomtickspeed"), Some(crate::world_state::RuleValue::Int(0)));
    assert_eq!(decoded.state.rule("dodaylightcycle"), Some(crate::world_state::RuleValue::Bool(true)));
    assert_eq!((decoded.state.difficulty, decoded.state.default_gamemode), (Difficulty::Peaceful, 2));
}

#[test]
fn missing_world_state_falls_back_to_defaults() {
    let mut tag = nbtx::Compound::new();
    tag.insert("RandomSeed".into(), nbtx::Value::Long(5));
    let decoded = decode_level_data(&with_header(tag)).unwrap();
    assert_eq!(decoded.seed, 5);
    assert_eq!(decoded.state, WorldState::default());
}

#[test]
fn level_data_without_weather_keys_reads_clear_weather() {
    let mut tag = nbtx::Compound::new();
    tag.insert("RandomSeed".into(), nbtx::Value::Long(5));
    tag.insert("dodaylightcycle".into(), nbtx::Value::Byte(0));
    let decoded = decode_level_data(&with_header(tag)).unwrap();
    assert_eq!(decoded.state.weather, Weather::default());
    assert!(decoded.state.rules.do_weather_cycle);
}

#[test]
fn weather_is_written_under_vanilla_keys() {
    let written = encode_level_data(None, &sample()).unwrap();
    let mut body = &written[8..];
    let tag: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(&mut body).unwrap();
    assert!(matches!(tag.get("rainLevel"), Some(nbtx::Value::Float(0.5))));
    assert!(matches!(tag.get("rainTime"), Some(nbtx::Value::Int(4321))));
    assert!(matches!(tag.get("lightningLevel"), Some(nbtx::Value::Float(1.0))));
    assert!(matches!(tag.get("lightningTime"), Some(nbtx::Value::Int(1234))));
    assert!(matches!(tag.get("doweathercycle"), Some(nbtx::Value::Byte(0))));
}

#[test]
fn unknown_fields_survive_a_save() {
    let mut tag = nbtx::Compound::new();
    tag.insert("RandomSeed".into(), nbtx::Value::Long(1));
    tag.insert("NetworkVersion".into(), nbtx::Value::Int(924));
    tag.insert("hasBeenLoadedInCreative".into(), nbtx::Value::Byte(1));

    let written = encode_level_data(Some(&with_header(tag)), &sample()).unwrap();
    let mut body = &written[8..];
    let preserved: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(&mut body).unwrap();
    assert!(matches!(preserved.get("NetworkVersion"), Some(nbtx::Value::Int(924))));
    assert!(matches!(preserved.get("hasBeenLoadedInCreative"), Some(nbtx::Value::Byte(1))));
    assert!(matches!(preserved.get("RandomSeed"), Some(nbtx::Value::Long(42))));
}

#[test]
fn a_void_world_keeps_the_vanilla_void_preset_across_saves() {
    let created = encode_level_data(
        None,
        &LevelData {
            generator: Some(WorldGenerator::Void),
            ..sample()
        },
    )
    .unwrap();
    let saved = encode_level_data(Some(&created), &sample()).unwrap();
    let mut body = &saved[8..];
    let nbtx::Value::Compound(tag) = nbtx::from_le_bytes::<nbtx::Value>(&mut body).unwrap() else {
        panic!("level.dat is a compound")
    };
    assert!(matches!(tag.get("Generator".as_bytes()), Some(nbtx::Value::Int(2))));
    assert!(matches!(tag.get("FlatWorldLayers".as_bytes()), Some(nbtx::Value::String(layers)) if layers.to_string().contains("\"preset_id\":\"TheVoid\"")));
}

#[test]
fn a_new_world_without_a_generator_is_infinite() {
    let mut body = &encode_level_data(None, &sample()).unwrap()[8..];
    let nbtx::Value::Compound(tag) = nbtx::from_le_bytes::<nbtx::Value>(&mut body).unwrap() else {
        panic!("level.dat is a compound")
    };
    assert!(matches!(tag.get("Generator".as_bytes()), Some(nbtx::Value::Int(1))));
}

#[test]
fn the_chorus_compound_survives_in_the_level_data() {
    let world = TempWorld::new("generator-settings");
    let mut storage = LevelStorage::open(&world.0, &registry(), 4).unwrap();
    let mut data = LevelData {
        name: "settings".into(),
        seed: 42,
        spawn: IVec3::new(1, 2, 3),
        generator: None,
        start_count: 1,
        chorus: nbtx::Compound::from_iter([
            (
                "generator".into(),
                nbtx::Value::Compound(nbtx::Compound::from_iter([("preset".into(), nbtx::Value::String("amplified".into()))])),
            ),
            ("extra".into(), nbtx::Value::Int(7)),
        ]),
        state: WorldState::default(),
    };
    storage.write_level_data(&data).unwrap();
    let read = storage.read_level_data().unwrap().unwrap().chorus;
    assert_eq!(read.len(), 2);
    assert!(matches!(read.get("extra".as_bytes()), Some(nbtx::Value::Int(7))));
    assert!(matches!(read.get("generator".as_bytes()), Some(nbtx::Value::Compound(generator)) if generator.len() == 1));

    data.chorus.clear();
    storage.write_level_data(&data).unwrap();
    assert!(storage.read_level_data().unwrap().unwrap().chorus.is_empty());
}

#[test]
fn a_damaged_level_dat_falls_back_to_the_previous_one() {
    let world = TempWorld::new("level-dat-old");
    let registry = registry();
    let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
    let mut data = LevelData {
        name: "world".to_owned(),
        seed: 42,
        spawn: IVec3::new(1, 70, -3),
        generator: None,
        start_count: 1,
        chorus: nbtx::Compound::new(),
        state: WorldState::default(),
    };
    storage.write_level_data(&data).unwrap();
    data.start_count = 2;
    storage.write_level_data(&data).unwrap();
    assert!(!world.0.join("level.dat.tmp").exists());
    std::fs::write(world.0.join("level.dat"), [1, 2, 3]).unwrap();
    let read = storage.read_level_data().unwrap().expect("the previous level.dat is used");
    assert_eq!((read.seed, read.start_count), (42, 1));
}
