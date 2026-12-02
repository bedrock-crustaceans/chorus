use crate::component::block_component::BlockComponent;
use crate::component::block_components::BlockComponents;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::state::block_state::BlockState;
use atomicow::CowArc;
use std::collections::HashMap;
use std::sync::Arc;

pub type BlockStates = HashMap<CowArc<'static, str>, BlockState>;

#[derive(Clone, Debug)]
pub struct CollisionShapeComponent {
    pub shape: fn(&BlockStates) -> Vec<CollisionVolume>,
}

impl BlockComponent for CollisionShapeComponent {}

impl CollisionShapeComponent {
    pub const fn new(shape: fn(&BlockStates) -> Vec<CollisionVolume>) -> Self {
        Self { shape }
    }
}

impl CollisionShapeComponent {
    pub fn resolve(mut components: BlockComponents, states: &BlockStates) -> BlockComponents {
        let Some(shape) = components.get::<CollisionShapeComponent>().map(|component| component.shape) else {
            return components;
        };
        let volumes = shape(states);
        components.remove::<CollisionBoxComponent>();
        components.remove::<CollisionBoxesComponent>();
        match volumes.as_slice() {
            [] => components.insert(CowArc::Owned(Arc::new(CollisionBoxComponent::enabled(false)))),
            [volume] => components.insert(CowArc::Owned(Arc::new(CollisionBoxComponent::new(volume.origin, volume.size)))),
            _ => components.insert(CowArc::Owned(Arc::new(CollisionBoxesComponent::owned(volumes)))),
        }
        components
    }
}
