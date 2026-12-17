use super::power::{Grid, Wires};
use super::reaction::SignalContext;
use super::signal::MAX_POWER;
use crate::block::component::comparator_component::ComparatorComponent;
use crate::block::component::repeater_component::RepeaterComponent;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const REDSTONE_TICK: i64 = 2;

fn input_from_back(grid: &Grid, position: IVec3, back: BlockFace) -> u8 {
    let source = back.step(position);
    let emitted = grid.emitted(source, back.get_opposite(), Wires::Included);
    if emitted >= MAX_POWER {
        return MAX_POWER;
    }
    match grid.wire(source) {
        Some(wire) => emitted.max(wire.power),
        None => emitted,
    }
}

fn side_input(grid: &Grid, position: IVec3, side: BlockFace, gates_only: bool) -> u8 {
    let neighbour = side.step(position);
    let signal = grid.signal(neighbour);
    if signal.diode {
        grid.strong_output(neighbour, side.get_opposite(), Wires::Included)
    } else if gates_only || !signal.is_participant() {
        0
    } else if signal.is_wire() {
        signal.wire.power
    } else if signal.conducts {
        grid.weak_output(neighbour, side.get_opposite(), Wires::Included)
    } else {
        grid.strong_output(neighbour, side.get_opposite(), Wires::Included)
    }
}

fn strongest_side(grid: &Grid, position: IVec3, back: BlockFace, gates_only: bool) -> u8 {
    side_input(grid, position, back.rotate_y_cw(), gates_only).max(side_input(grid, position, back.rotate_y_ccw(), gates_only))
}

fn repeater_delay(cx: &SignalContext, repeater: &RepeaterComponent) -> i64 {
    (cx.number(repeater.delay).unwrap_or(0) as i64 + 1) * REDSTONE_TICK
}

fn is_locked(cx: &SignalContext) -> bool {
    strongest_side(cx.grid, cx.position, cx.facing(), true) > 0
}

fn repeater_priority(cx: &SignalContext) -> i8 {
    let front = cx.facing().get_opposite();
    let ahead = cx.grid.signal(front.step(cx.position));
    if ahead.diode && ahead.facing == Some(front.get_opposite()) {
        -3
    } else if cx.signal.active {
        -2
    } else {
        -1
    }
}

fn schedule_repeater(cx: &mut SignalContext, repeater: &RepeaterComponent) {
    let (delay, priority) = (repeater_delay(cx, repeater), repeater_priority(cx));
    cx.fx.schedule_prioritized(cx.position, delay, priority);
}

pub fn repeater_changed(cx: &mut SignalContext, repeater: &RepeaterComponent) {
    if cx.number(repeater.delay).is_none() || is_locked(cx) {
        return;
    }
    let should_power = input_from_back(cx.grid, cx.position, cx.facing()) > 0;
    if cx.signal.active != should_power {
        schedule_repeater(cx, repeater);
    }
}

pub fn repeater_scheduled(cx: &mut SignalContext, repeater: &RepeaterComponent) {
    if cx.number(repeater.delay).is_none() || is_locked(cx) {
        return;
    }
    let should_power = input_from_back(cx.grid, cx.position, cx.facing()) > 0;
    if cx.signal.active && !should_power {
        cx.switch(false);
    } else if !cx.signal.active {
        cx.switch(true);
        if !should_power {
            schedule_repeater(cx, repeater);
        }
    }
}

pub fn repeater_used(cx: &mut SignalContext, repeater: &RepeaterComponent) -> bool {
    let Some(delay) = cx.number(repeater.delay) else {
        return false;
    };
    if let Some(block) = cx.signals().with_number(cx.block, repeater.delay, (delay + 1) % repeater.delays) {
        cx.set(block);
    }
    true
}

fn comparator_input(grid: &Grid, position: IVec3, back: BlockFace) -> u8 {
    let source = back.step(position);
    if let Some(signal) = grid.analog_output(source) {
        return signal;
    }
    let input = input_from_back(grid, position, back);
    if input < MAX_POWER && grid.is_conductor(source) {
        return grid.analog_output(back.step(source)).unwrap_or(input).max(input);
    }
    input
}

fn comparator_output(cx: &SignalContext, subtract: bool) -> u8 {
    let back = cx.facing();
    let input = comparator_input(cx.grid, cx.position, back);
    let side = strongest_side(cx.grid, cx.position, back, false);
    if subtract {
        input.saturating_sub(side)
    } else if input >= side {
        input
    } else {
        0
    }
}

pub fn comparator_changed(cx: &mut SignalContext, comparator: &ComparatorComponent) {
    let Some(subtract) = cx.flag(comparator.subtract) else {
        return;
    };
    let output = comparator_output(cx, subtract);
    if output != cx.grid.comparator_signal(cx.position) || cx.signal.active != (output > 0) {
        cx.schedule(REDSTONE_TICK);
    }
}

pub fn comparator_scheduled(cx: &mut SignalContext, comparator: &ComparatorComponent) {
    let Some(subtract) = cx.flag(comparator.subtract) else {
        return;
    };
    let output = comparator_output(cx, subtract);
    cx.fx.comparator_output(cx.position, output);
    if cx.signal.active != (output > 0) {
        cx.switch(output > 0);
    }
}

pub fn comparator_used(cx: &mut SignalContext, comparator: &ComparatorComponent) -> bool {
    let Some(subtract) = cx.flag(comparator.subtract) else {
        return false;
    };
    if let Some(block) = cx.signals().with_flag(cx.block, comparator.subtract, !subtract) {
        cx.set(block);
    }
    cx.schedule(REDSTONE_TICK);
    true
}
