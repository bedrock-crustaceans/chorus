use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripwireHookComponent {
    pub attached: &'static str,
    pub powered: &'static str,
    pub reach: i32,
}

impl BlockComponent for TripwireHookComponent {}
