use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::placement_filter_component::{PlacementFace, PlacementRule};
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::block_id;
use chorus_vanilla_data::placement::*;

const RULES: &[&[PlacementRule]] = &[
    AZALEA,
    DRY_VEGETATION,
    BAMBOO,
    SMALL_DRIPLEAF,
    BIG_DRIPLEAF,
    MANGROVE_PROPAGULE,
    CACTUS,
    SUGAR_CANE,
    VEGETATION,
    WATERLILY,
    SNOW_LAYER,
];
const DENIED: &[&[&str]] = &[KELP_DENIED, SEAGRASS_DENIED, SNOW_LAYER_DENIED];

fn lists() -> Vec<&'static [&'static str]> {
    let filters = RULES.iter().flat_map(|rules| rules.iter()).map(|rule| rule.block_filter);
    filters.chain(DENIED.iter().copied()).collect()
}

#[test]
fn every_listed_block_is_registered() {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    for identifier in lists().into_iter().flatten() {
        assert!(registry.get_block_id(identifier).is_some(), "{identifier}");
    }
}

#[test]
fn no_list_repeats_a_block() {
    for list in lists() {
        let mut sorted = list.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), list.len(), "{list:?}");
    }
}

#[test]
fn every_rule_names_a_face() {
    for rule in RULES.iter().flat_map(|rules| rules.iter()) {
        assert!(!rule.allowed_faces.is_empty());
        assert!(!rule.block_filter.is_empty());
    }
}

#[test]
fn vegetation_grows_on_dirt_but_not_stone() {
    let rule = &VEGETATION[0];
    assert!(rule.allowed_faces.contains(&PlacementFace::Up));
    assert!(rule.block_filter.contains(&block_id::DIRT));
    assert!(!rule.block_filter.contains(&block_id::STONE));
}

#[test]
fn a_propagule_also_hangs_from_leaves() {
    let hanging = MANGROVE_PROPAGULE.iter().find(|rule| rule.allowed_faces.contains(&PlacementFace::Down)).expect("a hanging rule");
    assert_eq!(hanging.block_filter, &[block_id::MANGROVE_LEAVES]);
}
