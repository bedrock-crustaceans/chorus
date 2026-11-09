use super::*;

fn sample() -> LevelData {
    LevelData {
        name: "world".to_owned(),
        seed: 42,
        spawn: IVec3::new(1, 70, -3),
        start_count: 3,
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
                pvp: false,
                show_coordinates: true,
            },
            time_sync_pending: false,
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
fn missing_world_state_falls_back_to_defaults() {
    let mut tag = nbtx::Compound::new();
    tag.insert("RandomSeed".into(), nbtx::Value::Long(5));
    let decoded = decode_level_data(&with_header(tag)).unwrap();
    assert_eq!(decoded.seed, 5);
    assert_eq!(decoded.state, WorldState::default());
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
