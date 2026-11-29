use super::component::{Comparator, Component, MAX_POWER, Repeater};
use super::effects::Effects;
use super::power::{Grid, Wires};
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const REDSTONE_TICK: i64 = 2;

pub const fn repeater_delay(repeater: Repeater) -> i64 {
    (repeater.delay as i64 + 1) * REDSTONE_TICK
}

fn input_from_back(grid: &Grid, position: IVec3, back: BlockFace) -> u8 {
    let source = back.step(position);
    let emitted = grid.emitted(source, back.get_opposite(), Wires::Included);
    if emitted >= MAX_POWER {
        return MAX_POWER;
    }
    match grid.component(source) {
        Some(Component::Wire(wire)) => emitted.max(wire.power),
        _ => emitted,
    }
}

fn side_input(grid: &Grid, position: IVec3, side: BlockFace, gates_only: bool) -> u8 {
    let neighbour = side.step(position);
    match grid.component(neighbour) {
        Some(Component::Repeater(_) | Component::Comparator(_)) => grid.strong_output(neighbour, side.get_opposite(), Wires::Included),
        Some(Component::Block) if !gates_only => MAX_POWER,
        Some(Component::Wire(wire)) if !gates_only => wire.power,
        Some(Component::Lamp { .. }) | None => 0,
        Some(_) if !gates_only => grid.strong_output(neighbour, side.get_opposite(), Wires::Included),
        Some(_) => 0,
    }
}

fn strongest_side(grid: &Grid, position: IVec3, back: BlockFace, gates_only: bool) -> u8 {
    side_input(grid, position, back.rotate_y_cw(), gates_only).max(side_input(grid, position, back.rotate_y_ccw(), gates_only))
}

pub fn repeater_input(grid: &Grid, position: IVec3, repeater: Repeater) -> u8 {
    input_from_back(grid, position, repeater.input)
}

pub fn repeater_locked(grid: &Grid, position: IVec3, repeater: Repeater) -> bool {
    strongest_side(grid, position, repeater.input, true) > 0
}

fn repeater_priority(grid: &Grid, position: IVec3, repeater: Repeater) -> i8 {
    let front = repeater.input.get_opposite();
    let feeds_a_diode = match grid.component(front.step(position)) {
        Some(Component::Repeater(other)) => other.input == front.get_opposite(),
        Some(Component::Comparator(other)) => other.input == front.get_opposite(),
        _ => false,
    };
    if feeds_a_diode {
        -3
    } else if repeater.powered {
        -2
    } else {
        -1
    }
}

pub fn repeater_evaluate(grid: &Grid, position: IVec3, repeater: Repeater, fx: &mut Effects) {
    if repeater_locked(grid, position, repeater) {
        return;
    }
    let should_power = repeater_input(grid, position, repeater) > 0;
    if repeater.powered != should_power {
        fx.schedule_prioritized(position, repeater_delay(repeater), repeater_priority(grid, position, repeater));
    }
}

pub fn repeater_tick(grid: &Grid, position: IVec3, repeater: Repeater, fx: &mut Effects) {
    if repeater_locked(grid, position, repeater) {
        return;
    }
    let should_power = repeater_input(grid, position, repeater) > 0;
    if repeater.powered && !should_power {
        fx.set(position, Component::Repeater(Repeater { powered: false, ..repeater }));
    } else if !repeater.powered {
        fx.set(position, Component::Repeater(Repeater { powered: true, ..repeater }));
        if !should_power {
            fx.schedule_prioritized(position, repeater_delay(repeater), repeater_priority(grid, position, repeater));
        }
    }
}

fn comparator_input(grid: &Grid, position: IVec3, back: BlockFace) -> u8 {
    let source = back.step(position);
    if let Some(signal) = grid.inventory_signal(source) {
        return signal;
    }
    let input = input_from_back(grid, position, back);
    if input < MAX_POWER && grid.is_conductor(source) {
        return grid.inventory_signal(back.step(source)).unwrap_or(input).max(input);
    }
    input
}

pub fn comparator_output(grid: &Grid, position: IVec3, comparator: Comparator) -> u8 {
    let input = comparator_input(grid, position, comparator.input);
    let side = strongest_side(grid, position, comparator.input, false);
    if comparator.subtract {
        input.saturating_sub(side)
    } else if input >= side {
        input
    } else {
        0
    }
}

pub fn comparator_evaluate(grid: &Grid, position: IVec3, comparator: Comparator, fx: &mut Effects) {
    let output = comparator_output(grid, position, comparator);
    if output != grid.comparator_signal(position) || comparator.lit != (output > 0) {
        fx.schedule(position, REDSTONE_TICK);
    }
}

pub fn comparator_tick(grid: &Grid, position: IVec3, comparator: Comparator, fx: &mut Effects) {
    let output = comparator_output(grid, position, comparator);
    fx.comparator_output(position, output);
    if comparator.lit != (output > 0) {
        fx.set(position, Component::Comparator(Comparator { lit: output > 0, ..comparator }));
    }
}

pub fn comparator_toggle(position: IVec3, comparator: Comparator, fx: &mut Effects) {
    fx.set(
        position,
        Component::Comparator(Comparator {
            subtract: !comparator.subtract,
            ..comparator
        }),
    );
    fx.schedule(position, REDSTONE_TICK);
}
