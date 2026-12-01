use super::component::{Bell, Bulb, Button, Component, DaylightDetector, Door, Gate, Lever, MAX_POWER, Observer, Plate, PlateKind, Torch, Trapdoor};
use super::diode::{self, REDSTONE_TICK};
use super::effects::Effects;
use super::hopper;
use super::launcher;
use super::notes;
use super::pistons;
use super::power::{Grid, Wires};
use super::rails;
use super::sound;
use super::table::{LIT, OPEN, POWERED, TOGGLE};
use super::tripwire;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const LAMP_TURN_OFF_DELAY: i64 = 4;
pub const DAYLIGHT_SAMPLE_INTERVAL: i64 = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contacts {
    pub living: u32,
    pub other: u32,
}

impl Contacts {
    pub const fn total(self) -> u32 {
        self.living + self.other
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    pub day_progress: f32,
    pub raining: bool,
    pub thundering: bool,
}

impl Environment {
    pub fn daylight_signal(self, inverted: bool) -> u8 {
        let darkness = if self.thundering {
            5.0
        } else if self.raining {
            3.0
        } else {
            0.0
        };
        let sky_light = (MAX_POWER as f32 - darkness).max(0.0);
        let angle = (self.day_progress - 0.25).rem_euclid(1.0) * std::f32::consts::TAU;
        let signal = if inverted {
            MAX_POWER as f32 - sky_light * angle.cos().clamp(0.0, 1.0)
        } else {
            (sky_light * angle.cos()).round()
        };
        signal.clamp(0.0, MAX_POWER as f32) as u8
    }
}

fn support_side(component: Component) -> Option<BlockFace> {
    match component {
        Component::Wire(_) | Component::Plate(_) | Component::Repeater(_) | Component::Comparator(_) => Some(BlockFace::Down),
        Component::Torch(torch) => Some(torch.mount),
        Component::Lever(lever) => Some(lever.orientation.mount()),
        Component::Button(button) => Some(button.facing.get_opposite()),
        _ => None,
    }
}

pub fn is_supported(grid: &Grid, position: IVec3, component: Component) -> bool {
    support_side(component).is_none_or(|side| {
        let support = side.step(position);
        grid.block(support).is_none_or(|block| grid.blocks.supports(block, side.get_opposite()))
    })
}

pub fn evaluate(grid: &Grid, position: IVec3, component: Component, fx: &mut Effects) {
    if !is_supported(grid, position, component) {
        fx.break_block(position);
        return;
    }
    match component {
        Component::Torch(torch) => torch_evaluate(grid, position, torch, fx),
        Component::Lamp { lit } => lamp_evaluate(grid, position, lit, fx),
        Component::Repeater(repeater) => diode::repeater_evaluate(grid, position, repeater, fx),
        Component::Comparator(comparator) => diode::comparator_evaluate(grid, position, comparator, fx),
        Component::Daylight(_) => fx.schedule(position, DAYLIGHT_SAMPLE_INTERVAL),
        Component::Door(door) => door_evaluate(grid, position, door, fx),
        Component::Trapdoor(trapdoor) => trapdoor_evaluate(grid, position, trapdoor, fx),
        Component::Gate(gate) => gate_evaluate(grid, position, gate, fx),
        Component::Bulb(bulb) => bulb_evaluate(grid, position, bulb, fx),
        Component::Bell(bell) => bell_evaluate(grid, position, bell, fx),
        Component::Tnt if grid.is_powered(position) => fx.ignite(position),
        Component::Rail(rail) => rails::evaluate(grid, position, rail, fx),
        Component::Hook(_) => fx.schedule(position, 1),
        Component::Piston(piston) => pistons::evaluate(grid, position, piston, fx),
        Component::PistonArm(arm) => pistons::evaluate_arm(grid, position, arm, fx),
        Component::NoteBlock => notes::evaluate(grid, position, fx),
        Component::Hopper(hopper) => hopper::evaluate(grid, position, hopper, fx),
        Component::Dropper(launcher) | Component::Dispenser(launcher) => launcher::evaluate(grid, position, component, launcher, fx),
        _ => {}
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TickContext {
    pub environment: Environment,
    pub contacts: Contacts,
    pub recent_torch_toggles: usize,
    pub now: i64,
}

pub const TORCH_BURNOUT_TOGGLES: usize = 8;
pub const TORCH_BURNOUT_WINDOW: i64 = 60;
pub const TORCH_RELIGHT_DELAY: i64 = 160;

pub fn tick(grid: &Grid, position: IVec3, component: Component, context: TickContext, fx: &mut Effects) {
    let TickContext {
        environment,
        contacts,
        recent_torch_toggles,
        now,
    } = context;
    match component {
        Component::Torch(torch) => torch_tick(grid, position, torch, recent_torch_toggles, fx),
        Component::Lamp { lit } => lamp_tick(grid, position, lit, fx),
        Component::Repeater(repeater) => diode::repeater_tick(grid, position, repeater, fx),
        Component::Comparator(comparator) => diode::comparator_tick(grid, position, comparator, fx),
        Component::Observer(observer) => observer_tick(position, observer, fx),
        Component::Button(button) => button_release(position, button, fx),
        Component::Plate(plate) => plate_tick(position, plate, contacts, fx),
        Component::Daylight(detector) => daylight_tick(position, detector, environment, fx),
        Component::Piston(piston) => pistons::tick(grid, position, piston, now, fx),
        Component::Tripwire(wire) => tripwire::string_tick(grid, position, wire, contacts, fx),
        Component::Hook(hook) => tripwire::hook_tick(grid, position, hook, fx),
        Component::Hopper(hopper) => hopper::tick(grid, position, hopper, fx),
        Component::Dropper(launcher) => launcher::tick(position, launcher, true, fx),
        Component::Dispenser(launcher) => launcher::tick(position, launcher, false, fx),
        _ => {}
    }
}

fn torch_is_unpowered(grid: &Grid, position: IVec3, torch: Torch) -> bool {
    grid.emitted(torch.mount.step(position), torch.mount.get_opposite(), Wires::Included) == 0
}

fn torch_evaluate(grid: &Grid, position: IVec3, torch: Torch, fx: &mut Effects) {
    if torch.lit != torch_is_unpowered(grid, position, torch) {
        fx.schedule(position, REDSTONE_TICK);
    }
}

fn torch_tick(grid: &Grid, position: IVec3, torch: Torch, recent_toggles: usize, fx: &mut Effects) {
    let should_light = torch_is_unpowered(grid, position, torch);
    if torch.lit == should_light {
        return;
    }
    if should_light && recent_toggles >= TORCH_BURNOUT_TOGGLES {
        fx.schedule(position, TORCH_RELIGHT_DELAY);
        return;
    }
    fx.set(position, Component::Torch(Torch { lit: should_light, ..torch }));
}

fn lamp_evaluate(grid: &Grid, position: IVec3, lit: bool, fx: &mut Effects) {
    let powered = grid.is_powered(position);
    match (lit, powered) {
        (false, true) => fx.set(position, Component::Lamp { lit: true }),
        (true, false) => fx.schedule(position, LAMP_TURN_OFF_DELAY),
        _ => {}
    }
}

fn lamp_tick(grid: &Grid, position: IVec3, lit: bool, fx: &mut Effects) {
    if lit && !grid.is_powered(position) {
        fx.set(position, Component::Lamp { lit: false });
    }
}

pub fn observe(position: IVec3, observer: Observer, fx: &mut Effects) {
    if !observer.powered {
        fx.schedule(position, REDSTONE_TICK);
    }
}

fn observer_tick(position: IVec3, observer: Observer, fx: &mut Effects) {
    fx.set(
        position,
        Component::Observer(Observer {
            powered: !observer.powered,
            ..observer
        }),
    );
    if !observer.powered {
        fx.schedule(position, REDSTONE_TICK);
    }
}

pub fn lever_toggle(position: IVec3, lever: Lever, fx: &mut Effects) {
    fx.set(position, Component::Lever(Lever { on: !lever.on, ..lever }));
    fx.sound(position, sound::LEVER, lever.on as i32);
}

pub fn button_press(position: IVec3, button: Button, fx: &mut Effects) {
    if button.pressed {
        return;
    }
    fx.set(position, Component::Button(Button { pressed: true, ..button }));
    fx.schedule(position, button.kind.press_duration());
    fx.sound(position, sound::BUTTON_ON, 0);
}

fn button_release(position: IVec3, button: Button, fx: &mut Effects) {
    if button.pressed {
        fx.set(position, Component::Button(Button { pressed: false, ..button }));
        fx.sound(position, sound::BUTTON_OFF, 0);
    }
}

pub fn plate_signal(kind: PlateKind, contacts: Contacts) -> u8 {
    match kind {
        PlateKind::Stone if contacts.living > 0 => MAX_POWER,
        PlateKind::Wood if contacts.total() > 0 => MAX_POWER,
        PlateKind::Light => contacts.total().min(MAX_POWER as u32) as u8,
        PlateKind::Heavy => contacts.total().min(150).div_ceil(10) as u8,
        _ => 0,
    }
}

pub const PLATE_RECHECK_INTERVAL: i64 = 20;

pub fn plate_contact(position: IVec3, plate: Plate, contacts: Contacts, fx: &mut Effects) {
    let signal = plate_signal(plate.kind, contacts);
    if signal <= plate.power {
        return;
    }
    fx.set(position, Component::Plate(Plate { power: signal, ..plate }));
    if plate.power == 0 {
        fx.sound(position, sound::PLATE_ON, 0);
        fx.schedule(position, PLATE_RECHECK_INTERVAL);
    }
}

fn plate_tick(position: IVec3, plate: Plate, contacts: Contacts, fx: &mut Effects) {
    let signal = plate_signal(plate.kind, contacts);
    if signal != plate.power {
        fx.set(position, Component::Plate(Plate { power: signal, ..plate }));
        if signal == 0 {
            fx.sound(position, sound::PLATE_OFF, 0);
        }
    }
    if signal > 0 {
        fx.schedule(position, PLATE_RECHECK_INTERVAL);
    }
}

fn daylight_tick(position: IVec3, detector: DaylightDetector, environment: Environment, fx: &mut Effects) {
    let signal = environment.daylight_signal(detector.inverted);
    if signal != detector.power {
        fx.set(position, Component::Daylight(DaylightDetector { power: signal, ..detector }));
    }
    fx.schedule(position, DAYLIGHT_SAMPLE_INTERVAL);
}

pub fn daylight_toggle(position: IVec3, detector: DaylightDetector, environment: Environment, fx: &mut Effects) {
    let inverted = !detector.inverted;
    fx.set(
        position,
        Component::Daylight(DaylightDetector {
            inverted,
            power: environment.daylight_signal(inverted),
        }),
    );
}

fn door_evaluate(grid: &Grid, position: IVec3, door: Door, fx: &mut Effects) {
    if door.upper {
        return;
    }
    let powered = grid.is_powered(position) || grid.is_powered(BlockFace::Up.step(position));
    if powered != door.open {
        door_set(grid, position, door, powered, fx);
    }
}

pub fn door_set(grid: &Grid, position: IVec3, door: Door, open: bool, fx: &mut Effects) {
    let (lower, upper) = if door.upper {
        (BlockFace::Down.step(position), position)
    } else {
        (position, BlockFace::Up.step(position))
    };
    for half in [lower, upper] {
        if let Some(Component::Door(part)) = grid.component(half)
            && let Some(block) = grid.blocks.with_flag(part.block, OPEN, part.open, open)
        {
            fx.set_block(half, block);
        }
    }
    fx.sound(lower, if open { sound::DOOR_OPEN } else { sound::DOOR_CLOSE }, 0);
}

fn trapdoor_evaluate(grid: &Grid, position: IVec3, trapdoor: Trapdoor, fx: &mut Effects) {
    let powered = grid.is_powered(position);
    if powered != trapdoor.open {
        trapdoor_set(grid, position, trapdoor, powered, fx);
    }
}

pub fn trapdoor_set(grid: &Grid, position: IVec3, trapdoor: Trapdoor, open: bool, fx: &mut Effects) {
    if let Some(block) = grid.blocks.with_flag(trapdoor.block, OPEN, trapdoor.open, open) {
        fx.set_block(position, block);
        fx.sound(position, if open { sound::TRAPDOOR_OPEN } else { sound::TRAPDOOR_CLOSE }, 0);
    }
}

fn gate_evaluate(grid: &Grid, position: IVec3, gate: Gate, fx: &mut Effects) {
    let powered = grid.is_powered(position);
    if powered != gate.open {
        gate_set(grid, position, gate, powered, fx);
    }
}

pub fn gate_set(grid: &Grid, position: IVec3, gate: Gate, open: bool, fx: &mut Effects) {
    if let Some(block) = grid.blocks.with_flag(gate.block, OPEN, gate.open, open) {
        fx.set_block(position, block);
        fx.sound(position, if open { sound::FENCE_GATE_OPEN } else { sound::FENCE_GATE_CLOSE }, 0);
    }
}

fn bulb_evaluate(grid: &Grid, position: IVec3, bulb: Bulb, fx: &mut Effects) {
    let powered = grid.is_powered(position);
    if powered == bulb.powered {
        return;
    }
    let lit = if powered { !bulb.lit } else { bulb.lit };
    let block = grid
        .blocks
        .with_flag(bulb.block, POWERED, bulb.powered, powered)
        .and_then(|block| grid.blocks.with_flag(block, LIT, bulb.lit, lit));
    if let Some(block) = block {
        fx.set_block(position, block);
        if lit != bulb.lit {
            fx.sound(position, if lit { sound::BULB_ON } else { sound::BULB_OFF }, 0);
        }
    }
}

fn bell_evaluate(grid: &Grid, position: IVec3, bell: Bell, fx: &mut Effects) {
    let powered = grid.is_powered(position);
    if powered == bell.powered {
        return;
    }
    if let Some(block) = grid.blocks.with_flag(bell.block, TOGGLE, bell.powered, powered) {
        fx.set_block(position, block);
        if powered {
            fx.sound(position, sound::BELL, 0);
        }
    }
}
