use super::diode::REDSTONE_TICK;
use super::power::{Grid, Wires};
use super::reaction::{SignalContext, SignalReaction};
use super::signal::MAX_POWER;
use crate::block::BlockId;
use crate::block::component::support_component::{SupportComponent, SupportFaces};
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

fn supports(grid: &Grid, block: BlockId, face: BlockFace) -> bool {
    match grid.registries.blocks.component::<SupportComponent>(block).map(|support| support.faces) {
        Some(SupportFaces::All) => true,
        Some(SupportFaces::Top) => face == BlockFace::Up,
        Some(SupportFaces::None) | None => grid.blocks.is_conductor(block),
    }
}

pub fn is_supported_on(grid: &Grid, position: IVec3, support: Option<BlockFace>) -> bool {
    support.is_none_or(|side| {
        let support = side.step(position);
        grid.block(support).is_none_or(|block| supports(grid, block, side.get_opposite()))
    })
}

pub const PLATE_RECHECK_INTERVAL: i64 = 20;

#[derive(Debug)]
pub struct LightWhenPowered {
    pub off_delay: i64,
}

impl SignalReaction for LightWhenPowered {
    fn input_changed(&self, cx: &mut SignalContext) {
        match (cx.signal.active, cx.is_powered()) {
            (false, true) => cx.switch(true),
            (true, false) => cx.schedule(self.off_delay),
            _ => {}
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        if cx.signal.active && !cx.is_powered() {
            cx.switch(false);
        }
    }
}

#[derive(Debug)]
pub struct OpenWhenPowered {
    pub open: &'static str,
    pub halves: Option<&'static str>,
    pub sounds: [&'static str; 2],
}

impl OpenWhenPowered {
    fn sound(&self, open: bool) -> &'static str {
        if open { self.sounds[0] } else { self.sounds[1] }
    }

    fn set(&self, cx: &mut SignalContext, open: bool) {
        let Some(upper_state) = self.halves else {
            if let Some(block) = cx.signals().with_flag(cx.block, self.open, open) {
                cx.set(block);
                cx.sound(self.sound(open), 0);
            }
            return;
        };
        let lower = if cx.flag(upper_state) == Some(true) { BlockFace::Down.step(cx.position) } else { cx.position };
        for half in [lower, BlockFace::Up.step(lower)] {
            if cx.is_same_kind(half)
                && let Some(block) = cx.grid.block(half).and_then(|part| cx.signals().with_flag(part, self.open, open))
            {
                cx.fx.set_block(half, block);
            }
        }
        cx.fx.sound(lower, self.sound(open), 0);
    }
}

impl SignalReaction for OpenWhenPowered {
    fn input_changed(&self, cx: &mut SignalContext) {
        let Some(open) = cx.flag(self.open) else {
            return;
        };
        let powered = match self.halves {
            Some(upper_state) => {
                if cx.flag(upper_state) != Some(false) {
                    return;
                }
                cx.is_powered() || cx.is_powered_at(BlockFace::Up.step(cx.position))
            }
            None => cx.is_powered(),
        };
        if powered != open {
            self.set(cx, powered);
        }
    }

    fn used(&self, cx: &mut SignalContext) -> bool {
        let Some(open) = cx.flag(self.open) else {
            return false;
        };
        self.set(cx, !open);
        true
    }
}

#[derive(Debug)]
pub struct ToggleOnRisingEdge {
    pub lit: &'static str,
    pub powered: &'static str,
    pub sounds: [&'static str; 2],
}

impl SignalReaction for ToggleOnRisingEdge {
    fn input_changed(&self, cx: &mut SignalContext) {
        let (Some(lit), Some(was_powered)) = (cx.flag(self.lit), cx.flag(self.powered)) else {
            return;
        };
        let powered = cx.is_powered();
        if powered == was_powered {
            return;
        }
        let now_lit = if powered { !lit } else { lit };
        let signals = cx.signals();
        let block = signals.with_flag(cx.block, self.powered, powered).and_then(|block| signals.with_flag(block, self.lit, now_lit));
        if let Some(block) = block {
            cx.set(block);
            if now_lit != lit {
                cx.sound(if now_lit { self.sounds[0] } else { self.sounds[1] }, 0);
            }
        }
    }
}

#[derive(Debug)]
pub struct RingOnRisingEdge {
    pub state: &'static str,
    pub sound: &'static str,
}

impl SignalReaction for RingOnRisingEdge {
    fn input_changed(&self, cx: &mut SignalContext) {
        let Some(was_powered) = cx.flag(self.state) else {
            return;
        };
        let powered = cx.is_powered();
        if powered != was_powered && cx.set_flag(self.state, powered) && powered {
            cx.sound(self.sound, 0);
        }
    }
}

#[derive(Debug)]
pub struct IgniteWhenPowered;

impl SignalReaction for IgniteWhenPowered {
    fn input_changed(&self, cx: &mut SignalContext) {
        if cx.is_powered() {
            cx.fx.ignite(cx.position);
        }
    }
}

#[derive(Debug)]
pub struct ToggleOnUse {
    pub sound: &'static str,
}

impl SignalReaction for ToggleOnUse {
    fn used(&self, cx: &mut SignalContext) -> bool {
        let on = cx.signal.active;
        cx.switch(!on);
        cx.sound(self.sound, on as i32);
        true
    }
}

#[derive(Debug)]
pub struct PulseOnUse {
    pub duration: i64,
    pub sounds: [&'static str; 2],
}

impl SignalReaction for PulseOnUse {
    fn used(&self, cx: &mut SignalContext) -> bool {
        if !cx.signal.active {
            cx.switch(true);
            cx.schedule(self.duration);
            cx.sound(self.sounds[0], 0);
        }
        true
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        if cx.signal.active {
            cx.switch(false);
            cx.sound(self.sounds[1], 0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    Living,
    Any,
    Count,
    Tens,
}

impl Weighting {
    pub fn level(self, contacts: Contacts) -> u8 {
        match self {
            Weighting::Living if contacts.living > 0 => MAX_POWER,
            Weighting::Any if contacts.total() > 0 => MAX_POWER,
            Weighting::Count => contacts.total().min(MAX_POWER as u32) as u8,
            Weighting::Tens => contacts.total().min(150).div_ceil(10) as u8,
            _ => 0,
        }
    }
}

#[derive(Debug)]
pub struct PressurePlate {
    pub level: &'static str,
    pub weighting: Weighting,
    pub recheck: i64,
    pub sounds: [&'static str; 2],
}

impl PressurePlate {
    fn set_level(&self, cx: &mut SignalContext, level: u8) {
        if let Some(block) = cx.signals().with_number(cx.block, self.level, level as i32) {
            cx.set(block);
        }
    }
}

impl SignalReaction for PressurePlate {
    fn touched(&self, cx: &mut SignalContext, contacts: Contacts) {
        let level = self.weighting.level(contacts);
        if level <= cx.signal.level {
            return;
        }
        self.set_level(cx, level);
        if cx.signal.level == 0 {
            cx.sound(self.sounds[0], 0);
            cx.schedule(self.recheck);
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let level = self.weighting.level(cx.contacts);
        if level != cx.signal.level {
            self.set_level(cx, level);
            if level == 0 {
                cx.sound(self.sounds[1], 0);
            }
        }
        if level > 0 {
            cx.schedule(self.recheck);
        }
    }
}

#[derive(Debug)]
pub struct DaylightSensor {
    pub inverted: bool,
    pub level: &'static str,
    pub interval: i64,
}

impl SignalReaction for DaylightSensor {
    fn input_changed(&self, cx: &mut SignalContext) {
        cx.schedule(self.interval);
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let level = cx.environment.daylight_signal(self.inverted);
        if level != cx.signal.level
            && let Some(block) = cx.signals().with_number(cx.block, self.level, level as i32)
        {
            cx.set(block);
        }
        cx.schedule(self.interval);
    }

    fn used(&self, cx: &mut SignalContext) -> bool {
        let level = cx.environment.daylight_signal(!self.inverted) as i32;
        let signals = cx.signals();
        if let Some(block) = signals.twin(cx.block).and_then(|twin| signals.with_number(twin, self.level, level)) {
            cx.set(block);
        }
        true
    }
}

#[derive(Debug)]
pub struct Inverter {
    pub burnout: usize,
    pub window: i64,
    pub relight: i64,
}

impl Inverter {
    fn is_unpowered(cx: &SignalContext) -> bool {
        let mount = cx.facing();
        cx.grid.emitted(mount.step(cx.position), mount.get_opposite(), Wires::Included) == 0
    }
}

impl SignalReaction for Inverter {
    fn input_changed(&self, cx: &mut SignalContext) {
        if cx.signal.active != Self::is_unpowered(cx) {
            cx.schedule(REDSTONE_TICK);
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let should_light = Self::is_unpowered(cx);
        if cx.signal.active == should_light {
            return;
        }
        if should_light && cx.recent_toggles >= self.burnout {
            cx.schedule(self.relight);
            return;
        }
        cx.switch(should_light);
    }

    fn toggle_window(&self) -> i64 {
        self.window
    }
}

#[derive(Debug)]
pub struct PulseOnChange;

impl SignalReaction for PulseOnChange {
    fn observed(&self, cx: &mut SignalContext) {
        if !cx.signal.active {
            cx.schedule(REDSTONE_TICK);
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let active = cx.signal.active;
        cx.switch(!active);
        if !active {
            cx.schedule(REDSTONE_TICK);
        }
    }
}
