use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpreadsOnto {
    pub bare: &'static str,
}

impl BlockComponent for SpreadsOnto {}
