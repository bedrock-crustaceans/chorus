use crate::component::block_component::BlockComponent;
use glam::Vec3;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionVolume {
    pub origin: Vec3,
    pub size: Vec3,
}

impl CollisionVolume {
    pub const fn new(origin: Vec3, size: Vec3) -> Self {
        Self { origin, size }
    }
}

#[derive(Clone, Debug)]
pub struct CollisionBoxesComponent {
    pub volumes: Cow<'static, [CollisionVolume]>,
}

impl BlockComponent for CollisionBoxesComponent {}

impl CollisionBoxesComponent {
    pub const fn new(volumes: &'static [CollisionVolume]) -> Self {
        Self { volumes: Cow::Borrowed(volumes) }
    }

    pub fn owned(volumes: Vec<CollisionVolume>) -> Self {
        Self { volumes: Cow::Owned(volumes) }
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.volumes.iter().fold(None, |bounds, volume| {
            let (min, max) = (volume.origin, volume.origin + volume.size);
            Some(bounds.map_or((min, max), |(low, high): (Vec3, Vec3)| (low.min(min), high.max(max))))
        })
    }
}
