use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::block_component::BlockComponent;
use chorus_core::math::Aabb;
use glam::{IVec3, Vec3};

pub struct ShapeContext<'a> {
    pub registry: &'a BlockRegistry,
    pub block: BlockId,
    pub position: IVec3,
    pub block_at: &'a dyn Fn(IVec3) -> Option<BlockId>,
}

impl ShapeContext<'_> {
    pub fn neighbour(&self, offset: IVec3) -> Option<BlockId> {
        (self.block_at)(self.position + offset)
    }

    pub fn same_block_at(&self, offset: IVec3) -> bool {
        self.neighbour(offset).is_some_and(|neighbour| self.registry.same_block_type(self.block, neighbour))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum SelectionBoxComponent {
    Fixed { origin: Vec3, size: Vec3 },
    Dynamic(fn(&ShapeContext) -> Aabb),
}

impl BlockComponent for SelectionBoxComponent {}

impl SelectionBoxComponent {
    pub const fn full() -> SelectionBoxComponent {
        Self::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))
    }

    pub const fn new(origin: Vec3, size: Vec3) -> SelectionBoxComponent {
        Self::Fixed { origin, size }
    }

    pub fn extents(&self, context: &ShapeContext) -> Aabb {
        match self {
            Self::Fixed { origin, size } => Aabb::new(*origin, *origin + *size),
            Self::Dynamic(shape) => shape(context),
        }
    }
}

impl Default for SelectionBoxComponent {
    fn default() -> Self {
        Self::full()
    }
}
