use super::component::{Component, Hopper};
use super::effects::Effects;
use super::power::Grid;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const HOPPER_INTERVAL: i64 = 8;

pub fn evaluate(grid: &Grid, position: IVec3, hopper: Hopper, fx: &mut Effects) {
    let locked = grid.is_powered(position);
    if locked != hopper.locked {
        fx.set(position, Component::Hopper(Hopper { locked, ..hopper }));
    }
    if !locked {
        fx.schedule_aligned(position, HOPPER_INTERVAL);
    }
}

pub fn tick(grid: &Grid, position: IVec3, hopper: Hopper, fx: &mut Effects) {
    if grid.is_powered(position) {
        if !hopper.locked {
            fx.set(position, Component::Hopper(Hopper { locked: true, ..hopper }));
        }
        return;
    }
    fx.move_item(position, hopper.facing.step(position), hopper.facing.get_opposite());
    fx.move_item(BlockFace::Up.step(position), position, BlockFace::Up);
    fx.collect(position);
    fx.schedule_aligned(position, HOPPER_INTERVAL);
}
