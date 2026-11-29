use super::component::{Component, Hook, Tripwire};
use super::devices::Contacts;
use super::effects::Effects;
use super::power::Grid;
use super::table::{ATTACHED, POWERED};
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

const WIRE_REACH: i32 = 41;
const RELEASE_RECHECK: i64 = 10;

fn wake_hooks(grid: &Grid, position: IVec3, fx: &mut Effects) {
    for side in BlockFace::HORIZONTAL {
        let mut cell = side.step(position);
        for _ in 0..WIRE_REACH {
            match grid.component(cell) {
                Some(Component::Tripwire(_)) => cell = side.step(cell),
                Some(Component::Hook(_)) => {
                    fx.schedule(cell, 1);
                    break;
                }
                _ => break,
            }
        }
    }
}

fn set_string(grid: &Grid, position: IVec3, wire: Tripwire, powered: bool, fx: &mut Effects) {
    if let Some(block) = grid.blocks.with_flag(wire.block, POWERED, wire.powered, powered) {
        fx.set_block(position, block);
        if powered {
            fx.schedule(position, RELEASE_RECHECK);
        }
        wake_hooks(grid, position, fx);
    }
}

pub fn string_contact(grid: &Grid, position: IVec3, wire: Tripwire, contacts: Contacts, fx: &mut Effects) {
    if contacts.total() > 0 && !wire.powered {
        set_string(grid, position, wire, true, fx);
    }
}

pub fn string_tick(grid: &Grid, position: IVec3, wire: Tripwire, contacts: Contacts, fx: &mut Effects) {
    let stepped_on = contacts.total() > 0;
    if stepped_on != wire.powered {
        set_string(grid, position, wire, stepped_on, fx);
    } else if stepped_on {
        fx.schedule(position, RELEASE_RECHECK);
    }
}

struct Line {
    partner: Option<IVec3>,
    tripped: bool,
}

fn scan(grid: &Grid, position: IVec3, hook: Hook) -> Line {
    let mut line = Line { partner: None, tripped: false };
    let mut cell = hook.facing.step(position);
    for _ in 0..WIRE_REACH {
        match grid.component(cell) {
            Some(Component::Tripwire(wire)) => {
                line.tripped |= wire.powered;
                cell = hook.facing.step(cell);
            }
            Some(Component::Hook(other)) if other.facing == hook.facing.get_opposite() => {
                line.partner = Some(cell);
                break;
            }
            _ => break,
        }
    }
    line
}

pub fn hook_tick(grid: &Grid, position: IVec3, hook: Hook, fx: &mut Effects) {
    let line = scan(grid, position, hook);
    let attached = line.partner.is_some();
    let powered = attached && line.tripped;
    if attached == hook.attached && powered == hook.powered {
        return;
    }
    let block = grid
        .blocks
        .with_flag(hook.block, ATTACHED, hook.attached, attached)
        .and_then(|block| grid.blocks.with_flag(block, POWERED, hook.powered, powered));
    if let Some(block) = block {
        fx.set_block(position, block);
    }
    if let Some(partner) = line.partner {
        fx.schedule(partner, 1);
    }
}
