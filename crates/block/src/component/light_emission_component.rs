use crate::component::block_component::BlockComponent;

#[derive(Clone, Debug)]
pub struct LightEmissionComponent {
    pub emission: i32,
}

pub const DEFAULT_LIGHT_EMISSION: i32 = 0;

impl BlockComponent for LightEmissionComponent {}
