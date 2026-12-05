use super::power::Grid;
use super::reaction::{SignalContext, SignalReaction};
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const CHAIN_LIMIT: u32 = 8;

fn axis(direction: u8) -> BlockFace {
    match direction {
        1..=3 => BlockFace::East,
        _ => BlockFace::North,
    }
}

fn fed_directly(grid: &Grid, position: IVec3) -> bool {
    grid.is_powered(position) || grid.is_powered(BlockFace::Up.step(position))
}

#[derive(Debug)]
pub struct PoweredRail {
    pub powered: &'static str,
    pub direction: &'static str,
    pub reach: u32,
}

impl PoweredRail {
    fn chain(&self, cx: &SignalContext, from: IVec3, direction: u8, forward: bool, distance: u32) -> bool {
        if distance >= self.reach {
            return false;
        }
        let step = if forward { axis(direction) } else { axis(direction).get_opposite() };
        let next = step.step(from);
        [next, BlockFace::Up.step(next), BlockFace::Down.step(next)].into_iter().any(|candidate| {
            if !cx.is_same_kind(candidate) {
                return false;
            }
            let Some(other) = cx.grid.block(candidate).and_then(|block| cx.grid.blocks.number(block, self.direction)) else {
                return false;
            };
            axis(other as u8) == axis(direction) && (fed_directly(cx.grid, candidate) || self.chain(cx, candidate, other as u8, forward, distance + 1))
        })
    }
}

impl SignalReaction for PoweredRail {
    fn input_changed(&self, cx: &mut SignalContext) {
        let (Some(direction), Some(was_powered)) = (cx.number(self.direction), cx.flag(self.powered)) else {
            return;
        };
        let direction = direction as u8;
        let powered = fed_directly(cx.grid, cx.position) || self.chain(cx, cx.position, direction, true, 0) || self.chain(cx, cx.position, direction, false, 0);
        if powered != was_powered {
            cx.set_flag(self.powered, powered);
        }
    }
}
