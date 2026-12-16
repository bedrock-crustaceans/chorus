mod bubbles;
mod dimension;
mod falling;
mod flow;
mod grass;

use crate::block_registry::BlockRegistry;
use crate::component::block_component::BlockComponent;
use atomicow::CowArc;
use glam::IVec3;
use std::any::Any;
use std::fmt::Debug;
use std::sync::Arc;

pub use bubbles::BubbleColumnTick;
pub use dimension::DimensionInfo;
pub use falling::FallingTick;
pub use flow::{DepthModel, FlowSpeed, FlowTick, Fluids, Hardening, Liquid, liquid_of};
pub use grass::GrassSpreadTick;

pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub trait TickWorld {
    fn registry(&self) -> &BlockRegistry;

    fn get_block(&self, pos: IVec3, layer: usize) -> Option<i32>;

    fn set_block(&mut self, pos: IVec3, layer: usize, block: i32) -> bool;

    fn schedule(&mut self, pos: IVec3, delay: u64) -> bool;

    fn raw_brightness(&self, _pos: IVec3) -> Option<u8> {
        None
    }
}

pub struct TickContext<'a> {
    pub world: &'a mut dyn TickWorld,
    pub dimension: &'a DimensionInfo,
    pub pos: IVec3,
    pub block: i32,
    random: &'a mut u64,
}

impl<'a> TickContext<'a> {
    pub fn new(world: &'a mut dyn TickWorld, dimension: &'a DimensionInfo, pos: IVec3, block: i32, random: &'a mut u64) -> Self {
        Self { world, dimension, pos, block, random }
    }

    pub fn random_below(&mut self, bound: u32) -> u32 {
        (((splitmix64(self.random) >> 32) * bound as u64) >> 32) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TickKind {
    Fluid,
    Falling,
    Other,
}

pub trait TickBehavior: Any + Debug + Send + Sync {
    fn tick(&self, _context: &mut TickContext) {}

    fn kind(&self) -> TickKind {
        TickKind::Other
    }

    fn updates_neighbours(&self) -> bool {
        true
    }

    fn persists(&self) -> bool {
        false
    }
}

pub trait RandomTickBehavior: Any + Debug + Send + Sync {
    fn random_tick(&self, context: &mut TickContext);
}

#[derive(Clone, Debug)]
pub struct TickComponent {
    pub delay: u64,
    pub priority: i8,
    pub behavior: CowArc<'static, dyn TickBehavior>,
}

impl TickComponent {
    pub const fn new(delay: u64, behavior: &'static dyn TickBehavior) -> Self {
        Self {
            delay,
            priority: 0,
            behavior: CowArc::Static(behavior),
        }
    }

    pub fn from_arc(delay: u64, behavior: Arc<dyn TickBehavior>) -> Self {
        Self {
            delay,
            priority: 0,
            behavior: CowArc::Owned(behavior),
        }
    }
}

impl BlockComponent for TickComponent {}

#[derive(Clone, Debug)]
pub struct RandomTickComponent {
    pub behavior: CowArc<'static, dyn RandomTickBehavior>,
}

impl RandomTickComponent {
    pub const fn new(behavior: &'static dyn RandomTickBehavior) -> Self {
        Self { behavior: CowArc::Static(behavior) }
    }

    pub fn from_arc(behavior: Arc<dyn RandomTickBehavior>) -> Self {
        Self { behavior: CowArc::Owned(behavior) }
    }
}

impl BlockComponent for RandomTickComponent {}
