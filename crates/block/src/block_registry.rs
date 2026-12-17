use crate::BlockId;
use crate::block_definition::BlockDefinition;
use crate::block_permutation::BlockPermutation;
use crate::client_definition::ClientBlockDefinition;
use crate::component::block_component::BlockComponent;
use crate::component::block_components::BlockComponents;
use crate::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use crate::component::light_emission_component::{DEFAULT_LIGHT_EMISSION, LightEmissionComponent};
use crate::component::placed_by_item_component::PlacedByItemComponent;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use atomicow::CowArc;
use bevy_ecs::prelude::Resource;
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
    item_blocks: FxHashMap<CowArc<'static, str>, i32>,
    client_definitions: Vec<ClientBlockDefinition>,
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
            client_definitions: Vec::new(),
            air: 0,
        }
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
            self.item_blocks.insert(placed.item.clone(), default);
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

    pub fn air(&self) -> BlockId {
        BlockId(self.air)
    }

    pub fn get_block_id(&self, identifier: &str) -> Option<BlockId> {
        self.default_hash.get(identifier).copied().map(BlockId)
    }

    pub fn get_block_id_with_states(&self, identifier: &str, states: &[(&str, BlockState)]) -> Option<BlockId> {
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
        self.indexed_hash.get(&(definition.identifier.clone(), index)).copied().map(BlockId)
    }

    pub fn with_state(&self, block: BlockId, name: &str, value: BlockState) -> Option<BlockId> {
        let permutation = self.get_permutation(block)?;
        let definition = self.definitions.get(permutation.get_identifier())?;
        let state = definition.states.iter().find(|state| state.identifier().as_ref() == name)?;
        if !(0..state.values_len() as i32).contains(&state.index_of(&value)) {
            return None;
        }
        let mut values = permutation.get_states().clone();
        values.insert(state.identifier().clone(), value);
        let index = BlockPermutation::compute_index(&values, definition.states.as_ref());
        self.indexed_hash.get(&(definition.identifier.clone(), index)).copied().map(BlockId)
    }

    pub fn get_block_id_lenient(&self, identifier: &str, states: &[(&str, BlockState)]) -> Option<BlockId> {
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
        self.indexed_hash.get(&(definition.identifier.clone(), index)).copied().map(BlockId)
    }
    pub fn block_for_item(&self, item: &str) -> Option<BlockId> {
        self.item_blocks.get(item).or_else(|| self.default_hash.get(item)).copied().map(BlockId)
    }

    pub fn get_components(&self, hash: BlockId) -> Option<&BlockComponents> {
        self.components.get(&hash.0)
    }

    pub fn component<T: BlockComponent>(&self, hash: BlockId) -> Option<&T> {
        self.components.get(&hash.0)?.get::<T>()
    }

    pub fn insert_component<T: BlockComponent>(&mut self, identifier: &str, component: T) -> bool {
        if !self.definitions.contains_key(identifier) {
            return false;
        }
        let component: CowArc<'static, dyn BlockComponent> = CowArc::Owned(Arc::new(component));
        let hashes: Vec<i32> = self.indexed_hash.iter().filter(|((block, _), _)| block.as_ref() == identifier).map(|(_, hash)| *hash).collect();
        for hash in hashes {
            self.components.entry(hash).or_default().insert(component.clone());
        }
        true
    }

    pub fn has_component<T: BlockComponent>(&self, hash: BlockId) -> bool {
        self.components.get(&hash.0).is_some_and(|components| components.contains::<T>())
    }

    pub fn blocks_with<T: BlockComponent>(&self) -> impl Iterator<Item = BlockId> + '_ {
        self.components.iter().filter(|(_, components)| components.contains::<T>()).map(|(&hash, _)| BlockId(hash))
    }

    pub fn light_dampening(&self, hash: BlockId) -> i32 {
        self.components
            .get(&hash.0)
            .and_then(|components| components.get::<LightDampeningComponent>())
            .map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening)
    }

    pub fn light_emission(&self, hash: BlockId) -> i32 {
        self.components
            .get(&hash.0)
            .and_then(|components| components.get::<LightEmissionComponent>())
            .map_or(DEFAULT_LIGHT_EMISSION, |component| component.emission)
    }

    pub fn get_permutation(&self, hash: BlockId) -> Option<&BlockPermutation> {
        self.permutations.get(&hash.0)
    }

    pub fn same_block_type(&self, a: BlockId, b: BlockId) -> bool {
        a == b || self.get_permutation(a).zip(self.get_permutation(b)).is_some_and(|(a, b)| a.get_identifier() == b.get_identifier())
    }

    pub fn permutation_table(&self) -> Arc<PermutationTable> {
        Arc::clone(&self.permutations)
    }

    pub fn permutations(&self) -> impl Iterator<Item = &BlockPermutation> {
        self.permutations.values()
    }

    pub fn get_random(&self) -> BlockId {
        BlockId(*self.default_hash.values().choose(&mut rand::rng()).expect("no hash found"))
    }

    pub fn get_all_block_ids(&self) -> Vec<BlockId> {
        self.default_hash.values().copied().map(BlockId).collect()
    }

    pub fn register_client_definition(&mut self, definition: ClientBlockDefinition) {
        self.client_definitions.push(definition);
    }

    pub fn client_definitions(&self) -> &[ClientBlockDefinition] {
        &self.client_definitions
    }
}
