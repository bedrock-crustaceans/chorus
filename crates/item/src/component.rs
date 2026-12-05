use rustc_hash::FxHashMap;
use std::any::{Any, TypeId};
use std::fmt::Debug;
use std::sync::Arc;

pub trait ItemComponent: Debug + Any + Send + Sync + 'static {}

#[derive(Clone, Debug, Default)]
pub struct ItemComponents {
    map: FxHashMap<TypeId, Arc<dyn ItemComponent>>,
}

impl ItemComponents {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with<T: ItemComponent>(mut self, component: T) -> Self {
        self.insert(component);
        self
    }

    pub fn insert<T: ItemComponent>(&mut self, component: T) {
        self.map.insert(TypeId::of::<T>(), Arc::new(component));
    }

    pub fn remove<T: ItemComponent>(&mut self) -> bool {
        self.map.remove(&TypeId::of::<T>()).is_some()
    }

    pub fn get<T: ItemComponent>(&self) -> Option<&T> {
        let component: &dyn Any = self.map.get(&TypeId::of::<T>())?.as_ref();
        component.downcast_ref::<T>()
    }

    pub fn contains<T: ItemComponent>(&self) -> bool {
        self.map.contains_key(&TypeId::of::<T>())
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
}
