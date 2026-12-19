use crate::component::block_component::BlockComponent;
use crate::state::block_state::BlockStateDefinition;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub enum Melts {
    Into { block: CowArc<'static, str>, in_nether: CowArc<'static, str> },
    Layer { state: CowArc<'static, BlockStateDefinition> },
}

impl BlockComponent for Melts {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThawsAbove {
    pub one_in: u32,
    pub retry: u32,
}

impl BlockComponent for ThawsAbove {}
