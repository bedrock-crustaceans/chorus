use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepeaterComponent {
    pub delay: &'static str,
    pub delays: i32,
}

impl BlockComponent for RepeaterComponent {}
