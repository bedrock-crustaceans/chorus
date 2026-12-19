use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopperBulbComponent {
    pub lit: CowArc<'static, str>,
    pub powered: CowArc<'static, str>,
    pub sounds: [CowArc<'static, str>; 2],
}

impl BlockComponent for CopperBulbComponent {}
