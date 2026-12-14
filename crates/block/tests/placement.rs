use atomicow::CowArc;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::survival_component::{Rule, SurvivalComponent};
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::block_id;
use glam::IVec3;

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

fn named_lists<'a>(rule: &'a Rule, lists: &mut Vec<&'a [CowArc<'static, str>]>) {
    match rule {
        Rule::Named { blocks, .. } => lists.push(blocks),
        Rule::Any(rules) | Rule::All(rules) => rules.iter().for_each(|rule| named_lists(rule, lists)),
        Rule::Not(rule) | Rule::From { rule, .. } | Rule::AnySide(rule) | Rule::EverySide(rule) | Rule::OnFaces { rule, .. } => named_lists(rule, lists),
        _ => {}
    }
}

fn lists(registry: &BlockRegistry) -> Vec<&[CowArc<'static, str>]> {
    let mut lists = Vec::new();
    for block in registry.get_all_block_ids() {
        if let Some(survival) = registry.component::<SurvivalComponent>(block) {
            named_lists(&survival.rule, &mut lists);
        }
    }
    lists
}

#[test]
fn every_named_block_is_registered() {
    let registry = registry();
    for identifier in lists(&registry).into_iter().flatten() {
        assert!(registry.get_block_id(identifier).is_some(), "{identifier}");
    }
}

#[test]
fn no_list_repeats_a_block() {
    for list in lists(&registry()) {
        let mut sorted = list.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), list.len(), "{list:?}");
    }
}

#[test]
fn vegetation_grows_on_dirt_but_not_stone() {
    let registry = registry();
    let grass = registry.get_block_id(block_id::SHORT_GRASS).unwrap();
    let on = |ground: &str| {
        let ground = registry.get_block_id(ground).unwrap();
        chorus_block::support::is_supported(&registry, grass, IVec3::ZERO, |at| Some(if at == IVec3::NEG_Y { ground } else { registry.air() }))
    };
    assert!(on(block_id::DIRT));
    assert!(!on(block_id::STONE));
}
