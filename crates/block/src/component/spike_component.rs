use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;
use atomicow::CowArc;

pub const SPIKE_BASE: &str = "base";
pub const SPIKE_MIDDLE: &str = "middle";
pub const SPIKE_FRUSTUM: &str = "frustum";
pub const SPIKE_TIP: &str = "tip";
pub const SPIKE_MERGE: &str = "merge";

#[derive(Clone, Debug)]
pub struct SpikeComponent {
    pub anchor: Orientation,
    pub thickness: CowArc<'static, str>,
}

impl SpikeComponent {
    pub const fn new(anchor: Orientation, thickness: &'static str) -> Self {
        Self {
            anchor,
            thickness: CowArc::Static(thickness),
        }
    }
}

impl BlockComponent for SpikeComponent {}
