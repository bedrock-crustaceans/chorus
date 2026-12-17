use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripwireComponent {
    pub powered: &'static str,
    pub reach: i32,
    pub recheck: i64,
}

impl BlockComponent for TripwireComponent {}
