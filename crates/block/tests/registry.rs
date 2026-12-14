use chorus_block::BlockId;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::block_registry::*;
use chorus_block::component::block_component::BlockComponent;
use chorus_block::component::light_dampening_component::DEFAULT_LIGHT_DAMPENING;
use chorus_block::component::light_emission_component::DEFAULT_LIGHT_EMISSION;
use chorus_block::state::block_state::BlockState;
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::block_id;

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

#[test]
fn every_bundled_definition_registers() {
    let registry = registry();
    assert_eq!(registry.get_all_block_ids().len(), DEFINITIONS.len());
}

#[test]
fn known_blocks_resolve_by_identifier() {
    let registry = registry();
    for identifier in [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK, block_id::DIRT] {
        assert!(registry.get_block_id(identifier).is_some(), "{identifier}");
    }
    assert_eq!(registry.get_block_id("minecraft:not_a_block"), None);
}

#[test]
fn known_blocks_have_distinct_ids() {
    let registry = registry();
    let ids: Vec<BlockId> = [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK].iter().map(|id| registry.get_block_id(id).unwrap()).collect();
    assert_ne!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
    assert_ne!(ids[0], ids[2]);
    assert_eq!(ids[0], BlockId(-604749536));
}

#[test]
fn ids_map_back_to_their_permutation_and_components() {
    let registry = registry();
    for identifier in [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK] {
        let id = registry.get_block_id(identifier).unwrap();
        assert_eq!(registry.get_permutation(id).unwrap().get_identifier(), identifier);
        assert_eq!(registry.get_permutation(id).unwrap().get_hash(), id.raw());
        assert!(registry.get_components(id).is_some());
    }
    assert!(registry.get_permutation(BlockId(12345)).is_none());
    assert!(registry.get_components(BlockId(12345)).is_none());
}

#[test]
fn registering_twice_produces_the_same_ids() {
    let a = registry();
    let b = registry();
    for identifier in [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK, block_id::ACACIA_LOG] {
        assert_eq!(a.get_block_id(identifier), b.get_block_id(identifier));
    }
}

#[test]
fn state_values_select_the_permutation() {
    let registry = registry();
    let default = registry.get_block_id(block_id::ACACIA_LOG).unwrap();
    let y = registry.get_block_id_with_states(block_id::ACACIA_LOG, &[("pillar_axis", "y".into())]).unwrap();
    let x = registry.get_block_id_with_states(block_id::ACACIA_LOG, &[("pillar_axis", "x".into())]).unwrap();
    let z = registry.get_block_id_with_states(block_id::ACACIA_LOG, &[("pillar_axis", "z".into())]).unwrap();

    assert_eq!(default, y);
    assert_eq!(registry.get_permutation(x).unwrap().get_state_value("pillar_axis"), Some(&BlockState::from("x")));
    assert_ne!(x, z);
    assert_ne!(x, y);
}

#[test]
fn unknown_states_and_values_are_rejected() {
    let registry = registry();
    assert_eq!(registry.get_block_id_with_states(block_id::ACACIA_LOG, &[("nope", "y".into())]), None);
    assert_eq!(registry.get_block_id_with_states(block_id::ACACIA_LOG, &[("pillar_axis", "w".into())]), None);
    assert_eq!(registry.get_block_id_with_states("minecraft:not_a_block", &[]), None);
}

#[test]
fn no_states_means_the_default_permutation() {
    let registry = registry();
    assert_eq!(registry.get_block_id_with_states(block_id::STONE, &[]), registry.get_block_id(block_id::STONE));
}

#[test]
fn an_invalid_definition_is_skipped() {
    let mut registry = BlockRegistry::new();
    registry.register(BlockDefinition::new("not an identifier", [], [], []));
    assert!(registry.get_all_block_ids().is_empty());
}

#[test]
fn light_dampening_follows_the_block_definitions() {
    let registry = registry();
    let dampening = |identifier: &str| registry.light_dampening(registry.get_block_id(identifier).unwrap());
    assert_eq!(dampening(block_id::STONE), 15);
    assert_eq!(dampening(block_id::AIR), 0);
    assert_eq!(dampening(block_id::GLASS), 0);
    assert_eq!(dampening(block_id::GLASS_PANE), 0);
    assert_eq!(dampening(block_id::WATER), 2);
    assert_eq!(dampening(block_id::OAK_LEAVES), 1);
    assert_eq!(dampening(block_id::TORCH), 0);
    assert_eq!(dampening("minecraft:oak_slab"), 15);
    assert_eq!(dampening("minecraft:barrier"), 0);
    assert_eq!(registry.light_dampening(BlockId(12345)), DEFAULT_LIGHT_DAMPENING);
}

#[test]
fn light_emission_follows_the_block_definitions() {
    let registry = registry();
    let emission = |identifier: &str| registry.light_emission(registry.get_block_id(identifier).unwrap());
    assert_eq!(emission(block_id::TORCH), 14);
    assert_eq!(emission(block_id::LAVA), 15);
    assert_eq!(emission("minecraft:glowstone"), 15);
    assert_eq!(emission(block_id::LIT_FURNACE), 13);
    assert_eq!(emission(block_id::FURNACE), 0);
    assert_eq!(emission(block_id::STONE), 0);
    assert_eq!(emission(block_id::AIR), 0);
    assert_eq!(emission("minecraft:soul_fire"), 10);
    assert_eq!(emission("minecraft:red_mushroom"), 0);
    assert_eq!(emission(block_id::LIGHT_BLOCK_15), 15);
    assert_eq!(registry.light_emission(BlockId(12345)), DEFAULT_LIGHT_EMISSION);
}

#[test]
fn state_dependent_emission_is_resolved_per_permutation() {
    let registry = registry();
    let emission = |identifier: &str, states: &[(&str, BlockState)]| registry.light_emission(registry.get_block_id_with_states(identifier, states).unwrap());
    assert_eq!(emission(block_id::CANDLE, &[("candles", 1.into()), ("lit", true.into())]), 6);
    assert_eq!(emission(block_id::CANDLE, &[("candles", 3.into()), ("lit", true.into())]), 12);
    assert_eq!(emission(block_id::CANDLE, &[("candles", 2.into()), ("lit", false.into())]), 0);
    assert_eq!(emission("minecraft:light_gray_candle", &[("candles", 0.into()), ("lit", true.into())]), 3);
    assert_eq!(emission("minecraft:white_candle_cake", &[("lit", true.into())]), 3);
    assert_eq!(emission("minecraft:white_candle_cake", &[("lit", false.into())]), 0);
    assert_eq!(emission(block_id::RESPAWN_ANCHOR, &[("respawn_anchor_charge", 0.into())]), 0);
    assert_eq!(emission(block_id::RESPAWN_ANCHOR, &[("respawn_anchor_charge", 3.into())]), 11);
    assert_eq!(emission(block_id::RESPAWN_ANCHOR, &[("respawn_anchor_charge", 4.into())]), 15);
    assert_eq!(emission("minecraft:campfire", &[("extinguished", true.into())]), 0);
    assert_eq!(emission("minecraft:campfire", &[("extinguished", false.into())]), 15);
}

#[test]
fn get_random_returns_a_registered_id() {
    let registry = registry();
    assert!(registry.get_permutation(registry.get_random()).is_some());
}

#[derive(Debug, PartialEq)]
struct Dusty(u8);
impl BlockComponent for Dusty {}

#[test]
fn components_attach_to_every_permutation_after_registration() {
    let mut registry = registry();
    assert!(!registry.insert_component("minecraft:not_a_block", Dusty(1)));
    assert!(registry.insert_component(block_id::SUSPICIOUS_GRAVEL, Dusty(1)));
    let default = registry.get_block_id(block_id::SUSPICIOUS_GRAVEL).unwrap();
    let brushed = registry.get_block_id_with_states(block_id::SUSPICIOUS_GRAVEL, &[("brushed_progress", BlockState::Int(2))]).unwrap();
    assert_ne!(default, brushed);
    assert_eq!(registry.component::<Dusty>(default), Some(&Dusty(1)));
    assert_eq!(registry.component::<Dusty>(brushed), Some(&Dusty(1)));
    assert!(!registry.has_component::<Dusty>(registry.get_block_id(block_id::GRAVEL).unwrap()));
    registry.insert_component(block_id::SUSPICIOUS_GRAVEL, Dusty(2));
    assert_eq!(registry.component::<Dusty>(brushed), Some(&Dusty(2)));
}
