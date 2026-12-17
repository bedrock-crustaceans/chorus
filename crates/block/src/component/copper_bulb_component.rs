use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopperBulbComponent {
    pub lit: &'static str,
    pub powered: &'static str,
    pub sounds: [&'static str; 2],
}

impl BlockComponent for CopperBulbComponent {}
