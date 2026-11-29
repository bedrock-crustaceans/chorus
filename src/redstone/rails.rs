use super::component::{Component, Rail};
use super::effects::Effects;
use super::power::Grid;
use super::table::RAIL_POWERED;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

const CHAIN_LIMIT: u32 = 8;

fn axis(direction: u8) -> BlockFace {
    match direction {
        1..=3 => BlockFace::East,
        _ => BlockFace::North,
    }
}

fn fed_directly(grid: &Grid, position: IVec3) -> bool {
    grid.is_powered(position) || grid.is_powered(BlockFace::Up.step(position))
}

fn chain_powered(grid: &Grid, from: IVec3, rail: Rail, forward: bool, distance: u32) -> bool {
    if distance >= CHAIN_LIMIT {
        return false;
    }
    let step = if forward { axis(rail.direction) } else { axis(rail.direction).get_opposite() };
    let next = step.step(from);
    [next, BlockFace::Up.step(next), BlockFace::Down.step(next)]
        .into_iter()
        .any(|candidate| match grid.component(candidate) {
            Some(Component::Rail(other)) if other.activator == rail.activator && axis(other.direction) == axis(rail.direction) => {
                fed_directly(grid, candidate) || chain_powered(grid, candidate, other, forward, distance + 1)
            }
            _ => false,
        })
}

pub fn evaluate(grid: &Grid, position: IVec3, rail: Rail, fx: &mut Effects) {
    let powered = fed_directly(grid, position) || chain_powered(grid, position, rail, true, 0) || chain_powered(grid, position, rail, false, 0);
    if powered != rail.powered
        && let Some(block) = grid.blocks.with_flag(rail.block, RAIL_POWERED, rail.powered, powered)
    {
        fx.set_block(position, block);
    }
}
