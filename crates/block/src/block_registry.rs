use crate::block_definition::BlockDefinition;
use crate::block_permutation::BlockPermutation;
use crate::component::block_component::BlockComponent;
use crate::component::block_components::BlockComponents;
use crate::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use crate::component::light_emission_component::{DEFAULT_LIGHT_EMISSION, LightEmissionComponent};
use crate::component::placed_by_item_component::PlacedByItemComponent;
use crate::r#impl::DEFINITIONS;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use atomicow::CowArc;
use bevy_ecs::prelude::{Commands, Resource};
use rand::prelude::IteratorRandom;
use rustc_hash::FxHashMap;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{info, warn};

pub type PermutationTable = FxHashMap<i32, BlockPermutation>;

#[derive(Resource)]
pub struct BlockRegistry {
    definitions: HashMap<CowArc<'static, str>, CowArc<'static, BlockDefinition>>,

    default_hash: HashMap<CowArc<'static, str>, i32>,
    indexed_hash: HashMap<(CowArc<'static, str>, u16), i32>,

    permutations: Arc<PermutationTable>,
    components: FxHashMap<i32, BlockComponents>,
    item_blocks: FxHashMap<&'static str, i32>,
    air: i32,
}

impl Default for BlockRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockRegistry {
    pub fn new() -> Self {
        Self {
            definitions: HashMap::new(),

            default_hash: HashMap::new(),
            indexed_hash: HashMap::new(),

            permutations: Arc::new(PermutationTable::default()),
            components: FxHashMap::default(),
            item_blocks: FxHashMap::default(),
            air: 0,
        }
    }

    #[tracing::instrument(name = "registry", skip_all)]
    pub fn init(mut commands: Commands) {
        let mut registry = Self::new();

        registry.register_all(DEFINITIONS.iter().copied());

        commands.insert_resource(registry);
    }

    pub fn register<D>(&mut self, definition: D)
    where
        D: Into<CowArc<'static, BlockDefinition>>,
    {
        let definition = definition.into();

        if let Err(message) = definition.validate() {
            warn!("failed to register {:?}: {}", definition.identifier, message);
            return;
        }

        let (default, permutations, components) = definition.generate();

        self.default_hash.insert(definition.identifier.clone(), default);
        if definition.identifier.as_ref() == crate::block_id::AIR {
            self.air = default;
        }
        if let Some(placed) = components.get(&default).and_then(|components| components.get::<PlacedByItemComponent>()) {
            self.item_blocks.insert(placed.item, default);
        }

        let indexed_hashes: HashMap<(CowArc<'static, str>, u16), i32> = permutations.iter().map(|(hash, p)| ((definition.identifier.clone(), p.get_index()), *hash)).collect();

        self.indexed_hash.extend(indexed_hashes);
        Arc::make_mut(&mut self.permutations).extend(permutations);
        self.components.extend(components);

        self.definitions.insert(definition.identifier.clone(), definition);
    }

    pub fn register_all<I, D>(&mut self, definitions: I)
    where
        I: IntoIterator<Item = D>,
        D: Into<CowArc<'static, BlockDefinition>>,
    {
        let before = self.definitions.len();

        for def in definitions {
            self.register(def);
        }

        info!("registered {} blocks", self.definitions.len() - before);
    }

    pub fn air(&self) -> i32 {
        self.air
    }

    pub fn get_block_id(&self, identifier: &str) -> Option<i32> {
        self.default_hash.get(identifier).copied()
    }

    pub fn get_block_id_with_states(&self, identifier: &str, states: &[(&str, BlockState)]) -> Option<i32> {
        let definition = self.definitions.get(identifier)?;
        let mut values = self.permutations.get(self.default_hash.get(identifier)?)?.get_states().clone();

        for (name, value) in states {
            let state = definition.states.iter().find(|state| state.identifier().as_ref() == *name)?;
            if !(0..state.values_len() as i32).contains(&state.index_of(value)) {
                return None;
            }
            values.insert(state.identifier().clone(), value.clone());
        }

        let index = BlockPermutation::compute_index(&values, definition.states.as_ref());
        self.indexed_hash.get(&(definition.identifier.clone(), index)).copied()
    }

    pub fn get_block_id_lenient(&self, identifier: &str, states: &[(&str, BlockState)]) -> Option<i32> {
        let definition = self.definitions.get(identifier)?;
        let mut values = self.permutations.get(self.default_hash.get(identifier)?)?.get_states().clone();

        for (name, value) in states {
            let Some(state) = definition.states.iter().find(|state| state.identifier().as_ref() == *name) else {
                continue;
            };
            let adjusted = match (state.as_ref(), value) {
                (BlockStateDefinition::Int { .. }, BlockState::Bool(value)) => BlockState::Int(*value as i32),
                (BlockStateDefinition::Bool { .. }, BlockState::Int(value)) => BlockState::Bool(*value != 0),
                _ => value.clone(),
            };
            if (0..state.values_len() as i32).contains(&state.index_of(&adjusted)) {
                values.insert(state.identifier().clone(), adjusted);
            }
        }

        let index = BlockPermutation::compute_index(&values, definition.states.as_ref());
        self.indexed_hash.get(&(definition.identifier.clone(), index)).copied()
    }
    pub fn block_for_item(&self, item: &str) -> Option<i32> {
        self.item_blocks.get(item).or_else(|| self.default_hash.get(item)).copied()
    }

    pub fn get_components(&self, hash: i32) -> Option<&BlockComponents> {
        self.components.get(&hash)
    }

    pub fn component<T: BlockComponent>(&self, hash: i32) -> Option<&T> {
        self.components.get(&hash)?.get::<T>()
    }

    pub fn has_component<T: BlockComponent>(&self, hash: i32) -> bool {
        self.components.get(&hash).is_some_and(|components| components.contains::<T>())
    }

    pub fn light_dampening(&self, hash: i32) -> i32 {
        self.components
            .get(&hash)
            .and_then(|components| components.get::<LightDampeningComponent>())
            .map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening)
    }

    pub fn light_emission(&self, hash: i32) -> i32 {
        self.components
            .get(&hash)
            .and_then(|components| components.get::<LightEmissionComponent>())
            .map_or(DEFAULT_LIGHT_EMISSION, |component| component.emission)
    }

    pub fn get_permutation(&self, hash: i32) -> Option<&BlockPermutation> {
        self.permutations.get(&hash)
    }

    pub fn same_block_type(&self, a: i32, b: i32) -> bool {
        a == b || self.get_permutation(a).zip(self.get_permutation(b)).is_some_and(|(a, b)| a.get_identifier() == b.get_identifier())
    }

    pub fn permutation_table(&self) -> Arc<PermutationTable> {
        Arc::clone(&self.permutations)
    }

    pub fn permutations(&self) -> impl Iterator<Item = &BlockPermutation> {
        self.permutations.values()
    }

    pub fn get_random(&self) -> i32 {
        *self.default_hash.values().choose(&mut rand::rng()).expect("no hash found")
    }

    pub fn get_all_block_ids(&self) -> Vec<i32> {
        self.default_hash.values().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_id;

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn every_bundled_definition_registers() {
        let registry = registry();
        assert_eq!(registry.definitions.len(), DEFINITIONS.len());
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
        let ids: Vec<i32> = [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK].iter().map(|id| registry.get_block_id(id).unwrap()).collect();
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
        assert_ne!(ids[0], ids[2]);
        assert_eq!(ids[0], -604749536);
    }

    #[test]
    fn ids_map_back_to_their_permutation_and_components() {
        let registry = registry();
        for identifier in [block_id::AIR, block_id::STONE, block_id::GRASS_BLOCK] {
            let id = registry.get_block_id(identifier).unwrap();
            assert_eq!(registry.get_permutation(id).unwrap().get_identifier(), identifier);
            assert_eq!(registry.get_permutation(id).unwrap().get_hash(), id);
            assert!(registry.get_components(id).is_some());
        }
        assert!(registry.get_permutation(12345).is_none());
        assert!(registry.get_components(12345).is_none());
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
        assert_eq!(registry.light_dampening(12345), DEFAULT_LIGHT_DAMPENING);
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
        assert_eq!(registry.light_emission(12345), DEFAULT_LIGHT_EMISSION);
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
}
