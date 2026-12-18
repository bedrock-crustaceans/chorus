use crate::component::block_component::BlockComponent;
use crate::state::block_state::BlockStateDefinition;

#[derive(Clone, Copy, Debug)]
pub enum Melts {
    Into { block: &'static str, in_nether: &'static str },
    Layer { state: &'static BlockStateDefinition },
}

impl BlockComponent for Melts {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThawsAbove {
    pub one_in: u32,
    pub retry: u32,
}

impl BlockComponent for ThawsAbove {}
