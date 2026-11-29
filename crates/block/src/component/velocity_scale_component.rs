use crate::component::block_component::BlockComponent;
use glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct VelocityScaleComponent {
    pub scale: Vec3,
}

impl BlockComponent for VelocityScaleComponent {}
