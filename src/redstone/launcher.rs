use super::component::{Component, Launcher};
use super::effects::Effects;
use super::power::Grid;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const LAUNCH_DELAY: i64 = 4;

fn with_trigger(component: Component, triggered: bool) -> Component {
    match component {
        Component::Dropper(launcher) => Component::Dropper(Launcher { triggered, ..launcher }),
        Component::Dispenser(launcher) => Component::Dispenser(Launcher { triggered, ..launcher }),
        other => other,
    }
}

pub fn evaluate(grid: &Grid, position: IVec3, component: Component, launcher: Launcher, fx: &mut Effects) {
    let powered = grid.is_powered(position) || grid.is_powered(BlockFace::Up.step(position));
    match (powered, launcher.triggered) {
        (true, false) => {
            fx.set(position, with_trigger(component, true));
            fx.schedule(position, LAUNCH_DELAY);
        }
        (false, true) => fx.set(position, with_trigger(component, false)),
        _ => {}
    }
}

pub fn tick(position: IVec3, launcher: Launcher, dropper: bool, fx: &mut Effects) {
    fx.launch(position, launcher.facing, dropper);
}
