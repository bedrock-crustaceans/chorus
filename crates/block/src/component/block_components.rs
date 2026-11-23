use crate::component::block_component::BlockComponent;
use atomicow::CowArc;
use rustc_hash::FxHashMap;
use std::any::TypeId;
use std::sync::Arc;

// yeah, most permutations of a block end up with the exact same set, so clones share one map
#[derive(Clone, Debug)]
pub struct BlockComponents {
    map: Arc<FxHashMap<TypeId, CowArc<'static, dyn BlockComponent>>>,
}

impl Default for BlockComponents {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockComponents {
    pub fn new() -> Self {
        Self { map: Arc::default() }
    }

    pub fn insert(&mut self, component: CowArc<'static, dyn BlockComponent>) {
        let component_ref: &dyn BlockComponent = &*component;
        let type_id = component_ref.as_any().type_id();

        Arc::make_mut(&mut self.map).insert(type_id, component);
    }

    pub fn get<T: BlockComponent>(&self) -> Option<&T> {
        self.map.get(&TypeId::of::<T>()).and_then(|component| {
            let component: &dyn BlockComponent = &**component;
            component.as_any().downcast_ref::<T>()
        })
    }

    pub fn contains<T: BlockComponent>(&self) -> bool {
        self.map.contains_key(&TypeId::of::<T>())
    }
}
