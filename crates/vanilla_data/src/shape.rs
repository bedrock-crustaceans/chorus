use crate::orientation::{HANGING, STAIR_FACING};
use chorus_block::component::spike_component::SpikeComponent;
use chorus_block::component::stair_corner_component::StairCornerComponent;

pub const STAIRCASE: StairCornerComponent = StairCornerComponent::new(STAIR_FACING, "upside_down_bit", "minecraft:corner");
pub const SPIKE: SpikeComponent = SpikeComponent::new(HANGING, "dripstone_thickness");
