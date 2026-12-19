use super::diode::REDSTONE_TICK;
use super::effects::SoundData;
use super::power::Wires;
use super::reaction::{SignalContext, Strike};
use super::signal::MAX_POWER;
use crate::block::component::bell_component::BellComponent;
use crate::block::component::button_component::ButtonComponent;
use crate::block::component::copper_bulb_component::CopperBulbComponent;
use crate::block::component::daylight_detector_component::DaylightDetectorComponent;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::lamp_component::LampComponent;
use crate::block::component::lectern_component::LecternComponent;
use crate::block::component::lever_component::LeverComponent;
use crate::block::component::observer_component::ObserverComponent;
use crate::block::component::openable_component::OpenableComponent;
use crate::block::component::pressure_plate_component::{PressurePlateComponent, Weighting};
use crate::block::component::target_component::TargetComponent;
use crate::block::component::torch_component::TorchComponent;
use crate::block::component::trapped_chest_component::TrappedChestComponent;
use crate::core::math::enums::block_face::BlockFace;
use atomicow::CowArc;
use glam::Vec3;

const TARGET_PULSE: i64 = 8;
const TARGET_LINGER: i64 = 20;
const TARGET_REACH: f32 = std::f32::consts::FRAC_1_SQRT_2;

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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

pub fn lamp_changed(cx: &mut SignalContext, lamp: &LampComponent) {
    match (cx.signal.active, cx.is_powered()) {
        (false, true) => cx.switch(true),
        (true, false) => cx.schedule(lamp.off_delay),
        _ => {}
    }
}

pub fn lamp_scheduled(cx: &mut SignalContext, _: &LampComponent) {
    if cx.signal.active && !cx.is_powered() {
        cx.switch(false);
    }
}

fn open_sound(openable: &OpenableComponent, open: bool) -> CowArc<'static, str> {
    openable.sounds[if open { 0 } else { 1 }].clone()
}

fn set_open(cx: &mut SignalContext, openable: &OpenableComponent, open: bool) {
    let Some(upper_state) = &openable.halves else {
        if let Some(block) = cx.signals().with_flag(cx.block, &openable.open, open) {
            cx.set(block);
            cx.sound(open_sound(openable, open));
        }
        return;
    };
    let lower = if cx.flag(upper_state) == Some(true) { BlockFace::Down.step(cx.position) } else { cx.position };
    for half in [lower, BlockFace::Up.step(lower)] {
        if cx.is_same_kind(half)
            && let Some(block) = cx.grid.block(half).and_then(|part| cx.signals().with_flag(part, &openable.open, open))
        {
            cx.fx.set_block(half, block);
        }
    }
    cx.fx.sound(lower, open_sound(openable, open), SoundData::Block);
}

pub fn openable_changed(cx: &mut SignalContext, openable: &OpenableComponent) {
    let Some(open) = cx.flag(&openable.open) else {
        return;
    };
    let powered = match &openable.halves {
        Some(upper_state) => {
            if cx.flag(upper_state) != Some(false) {
                return;
            }
            cx.is_powered() || cx.is_powered_at(BlockFace::Up.step(cx.position))
        }
        None => cx.is_powered(),
    };
    if powered != open {
        set_open(cx, openable, powered);
    }
}

pub fn openable_used(cx: &mut SignalContext, openable: &OpenableComponent) -> bool {
    let Some(open) = cx.flag(&openable.open) else {
        return false;
    };
    set_open(cx, openable, !open);
    true
}

pub fn copper_bulb_changed(cx: &mut SignalContext, bulb: &CopperBulbComponent) {
    let (Some(lit), Some(was_powered)) = (cx.flag(&bulb.lit), cx.flag(&bulb.powered)) else {
        return;
    };
    let powered = cx.is_powered();
    if powered == was_powered {
        return;
    }
    let now_lit = if powered { !lit } else { lit };
    let signals = cx.signals();
    let block = signals.with_flag(cx.block, &bulb.powered, powered).and_then(|block| signals.with_flag(block, &bulb.lit, now_lit));
    if let Some(block) = block {
        cx.set(block);
        if now_lit != lit {
            cx.sound(bulb.sounds[if now_lit { 0 } else { 1 }].clone());
        }
    }
}

pub fn bell_changed(cx: &mut SignalContext, bell: &BellComponent) {
    let Some(was_powered) = cx.flag(&bell.state) else {
        return;
    };
    let powered = cx.is_powered();
    if powered != was_powered && cx.set_flag(&bell.state, powered) && powered {
        cx.fx.sound(cx.position, bell.sound.clone(), SoundData::Value(-1));
    }
}

pub fn explosive_changed(cx: &mut SignalContext, _: &ExplosiveComponent) {
    if cx.is_powered() {
        cx.fx.ignite(cx.position);
    }
}

pub fn lever_used(cx: &mut SignalContext, lever: &LeverComponent) -> bool {
    let on = cx.signal.active;
    cx.switch(!on);
    cx.sound(lever.sounds[if on { 1 } else { 0 }].clone());
    true
}

pub fn button_used(cx: &mut SignalContext, button: &ButtonComponent) -> bool {
    if !cx.signal.active {
        cx.switch(true);
        cx.schedule(button.duration);
        cx.sound(button.sounds[0].clone());
    }
    true
}

pub fn button_scheduled(cx: &mut SignalContext, button: &ButtonComponent) {
    if cx.signal.active {
        cx.switch(false);
        cx.sound(button.sounds[1].clone());
    }
}

pub fn plate_level(weighting: Weighting, contacts: Contacts) -> u8 {
    match weighting {
        Weighting::Living if contacts.living > 0 => MAX_POWER,
        Weighting::Any if contacts.total() > 0 => MAX_POWER,
        Weighting::Count => contacts.total().min(MAX_POWER as u32) as u8,
        Weighting::Tens => contacts.total().min(150).div_ceil(10) as u8,
        _ => 0,
    }
}

fn set_plate_level(cx: &mut SignalContext, plate: &PressurePlateComponent, level: u8) {
    if let Some(block) = cx.signals().with_number(cx.block, &plate.level, level as i32) {
        cx.set(block);
    }
}

pub fn plate_touched(cx: &mut SignalContext, plate: &PressurePlateComponent, contacts: Contacts) {
    let level = plate_level(plate.weighting, contacts);
    if level <= cx.signal.level {
        return;
    }
    set_plate_level(cx, plate, level);
    if cx.signal.level == 0 {
        cx.sound(plate.sounds[0].clone());
        cx.schedule(plate.recheck);
    }
}

pub fn plate_scheduled(cx: &mut SignalContext, plate: &PressurePlateComponent) {
    let level = plate_level(plate.weighting, cx.contacts);
    if level != cx.signal.level {
        set_plate_level(cx, plate, level);
        if level == 0 {
            cx.sound(plate.sounds[1].clone());
        }
    }
    if level > 0 {
        cx.schedule(plate.recheck);
    }
}

pub fn daylight_changed(cx: &mut SignalContext, detector: &DaylightDetectorComponent) {
    cx.schedule(detector.interval);
}

pub fn daylight_scheduled(cx: &mut SignalContext, detector: &DaylightDetectorComponent) {
    let level = cx.environment.daylight_signal(detector.inverted);
    if level != cx.signal.level
        && let Some(block) = cx.signals().with_number(cx.block, &detector.level, level as i32)
    {
        cx.set(block);
    }
    cx.schedule(detector.interval);
}

pub fn daylight_used(cx: &mut SignalContext, detector: &DaylightDetectorComponent) -> bool {
    let level = cx.environment.daylight_signal(!detector.inverted) as i32;
    let signals = cx.signals();
    if let Some(block) = signals.twin(cx.block).and_then(|twin| signals.with_number(twin, &detector.level, level)) {
        cx.set(block);
    }
    true
}

fn torch_unpowered(cx: &SignalContext) -> bool {
    let mount = cx.facing();
    cx.grid.emitted(mount.step(cx.position), mount.get_opposite(), Wires::Included) == 0
}

pub fn torch_changed(cx: &mut SignalContext, _: &TorchComponent) {
    if cx.signal.active != torch_unpowered(cx) {
        cx.schedule(REDSTONE_TICK);
    }
}

pub fn torch_scheduled(cx: &mut SignalContext, torch: &TorchComponent) {
    let should_light = torch_unpowered(cx);
    if cx.signal.active == should_light {
        return;
    }
    if should_light && cx.recent_toggles >= torch.burnout {
        cx.schedule(torch.relight);
        return;
    }
    cx.switch(should_light);
}

pub fn observer_observed(cx: &mut SignalContext, _: &ObserverComponent) {
    if !cx.signal.active {
        cx.schedule(REDSTONE_TICK);
    }
}

pub fn observer_scheduled(cx: &mut SignalContext, _: &ObserverComponent) {
    let active = cx.signal.active;
    cx.switch(!active);
    if !active {
        cx.schedule(REDSTONE_TICK);
    }
}

pub fn target_struck(cx: &mut SignalContext, _: &TargetComponent, strike: Strike) {
    let offset = strike.point - (cx.position.as_vec3() + Vec3::splat(0.5));
    let level = target_level(offset);
    let lasts = if strike.lingers { TARGET_LINGER } else { TARGET_PULSE };
    let until = cx.now + lasts;
    cx.fx.emit(cx.position, level, until);
    cx.schedule(lasts);
}

pub fn target_scheduled(cx: &mut SignalContext, _: &TargetComponent) {
    let Some(emission) = cx.grid.containers.emitted(cx.grid.dimension, cx.position) else {
        return;
    };
    if emission.until > cx.now {
        cx.schedule(emission.until - cx.now);
    } else {
        cx.fx.emit(cx.position, 0, 0);
    }
}

fn target_level(offset: Vec3) -> u8 {
    let mut components = offset.abs().to_array();
    components.sort_by(f32::total_cmp);
    let distance = (components[0] * components[0] + components[1] * components[1]).sqrt();
    let scaled = ((TARGET_REACH - distance) * 16.0 / TARGET_REACH) as i32;
    scaled.clamp(1, MAX_POWER as i32) as u8
}

pub fn trapped_chest_viewed(cx: &mut SignalContext, _: &TrappedChestComponent, viewers: usize) {
    cx.fx.emit(cx.position, viewers.min(MAX_POWER as usize) as u8, 0);
}

pub fn lectern_scheduled(cx: &mut SignalContext, _: &LecternComponent) {
    let active = cx.signal.active;
    cx.switch(!active);
    if !active {
        cx.schedule(REDSTONE_TICK);
    }
}
