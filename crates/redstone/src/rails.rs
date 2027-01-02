use super::power::Grid;
use super::reaction::SignalContext;
use crate::block::component::powered_rail_component::PoweredRailComponent;
use crate::block::component::rail_component::RailComponent;
use crate::block::rail::{is_junction, lay};
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

fn axis(direction: u8) -> BlockFace {
    match direction {
        1..=3 => BlockFace::East,
        _ => BlockFace::North,
    }
}

fn fed_directly(grid: &Grid, position: IVec3) -> bool {
    grid.is_powered(position) || grid.is_powered(BlockFace::Up.step(position))
}

fn chain(cx: &SignalContext, rail: &PoweredRailComponent, from: IVec3, direction: u8, forward: bool, distance: u32) -> bool {
    if distance >= rail.reach {
        return false;
    }
    let step = if forward { axis(direction) } else { axis(direction).get_opposite() };
    let next = step.step(from);
    [next, BlockFace::Up.step(next), BlockFace::Down.step(next)].into_iter().any(|candidate| {
        if !cx.is_same_kind(candidate) {
            return false;
        }
        let Some(other) = cx.grid.block(candidate).and_then(|block| cx.grid.blocks.number(block, &rail.direction)) else {
            return false;
        };
        axis(other as u8) == axis(direction) && (fed_directly(cx.grid, candidate) || chain(cx, rail, candidate, other as u8, forward, distance + 1))
    })
}

pub fn rail_changed(cx: &mut SignalContext, rail: &RailComponent) {
    let (grid, registry) = (cx.grid, &cx.grid.registries.blocks);
    if !rail.curves || !is_junction(registry, cx.block, cx.position, |cell| grid.block(cell)) {
        return;
    }
    for (cell, block) in lay(registry, cx.block, cx.position, cx.is_powered(), |cell| grid.block(cell)) {
        if grid.block(cell) != Some(block) {
            cx.fx.set_block(cell, block);
        }
    }
}

pub fn powered_rail_changed(cx: &mut SignalContext, rail: &PoweredRailComponent) {
    let (Some(direction), Some(was_powered)) = (cx.number(&rail.direction), cx.flag(&rail.powered)) else {
        return;
    };
    let direction = direction as u8;
    let powered = fed_directly(cx.grid, cx.position) || chain(cx, rail, cx.position, direction, true, 0) || chain(cx, rail, cx.position, direction, false, 0);
    if powered != was_powered {
        cx.set_flag(&rail.powered, powered);
    }
}
