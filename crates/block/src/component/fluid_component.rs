use crate::component::block_component::BlockComponent;
use crate::component::liquid_detection_component::LiquidType;

#[derive(Clone, Debug)]
pub struct FluidComponent {
    pub liquid_type: LiquidType,
}

impl BlockComponent for FluidComponent {}
