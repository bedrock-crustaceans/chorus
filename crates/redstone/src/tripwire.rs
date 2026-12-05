use super::devices::Contacts;
use super::reaction::{SignalContext, SignalReaction};
use crate::core::math::enums::block_face::BlockFace;

pub const WIRE_REACH: i32 = 41;
pub const RELEASE_RECHECK: i64 = 10;

#[derive(Debug)]
pub struct TripwireString {
    pub powered: &'static str,
    pub hook: &'static str,
    pub reach: i32,
    pub recheck: i64,
}

impl TripwireString {
    fn set(&self, cx: &mut SignalContext, powered: bool) {
        if !cx.set_flag(self.powered, powered) {
            return;
        }
        if powered {
            cx.schedule(self.recheck);
        }
        for side in BlockFace::HORIZONTAL {
            let mut cell = side.step(cx.position);
            for _ in 0..self.reach {
                if cx.is_same_kind(cell) {
                    cell = side.step(cell);
                } else {
                    if cx.signals().reaction_key(cx.grid.signal(cell)) == Some(self.hook) {
                        cx.fx.schedule(cell, 1);
                    }
                    break;
                }
            }
        }
    }
}

impl SignalReaction for TripwireString {
    fn touched(&self, cx: &mut SignalContext, contacts: Contacts) {
        if contacts.total() > 0 && cx.flag(self.powered) == Some(false) {
            self.set(cx, true);
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let Some(powered) = cx.flag(self.powered) else {
            return;
        };
        let stepped_on = cx.contacts.total() > 0;
        if stepped_on != powered {
            self.set(cx, stepped_on);
        } else if stepped_on {
            cx.schedule(self.recheck);
        }
    }
}

#[derive(Debug)]
pub struct TripwireHook {
    pub attached: &'static str,
    pub powered: &'static str,
    pub string: &'static str,
    pub reach: i32,
}

impl SignalReaction for TripwireHook {
    fn input_changed(&self, cx: &mut SignalContext) {
        cx.schedule(1);
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let (Some(was_attached), Some(was_powered)) = (cx.flag(self.attached), cx.flag(self.powered)) else {
            return;
        };
        let facing = cx.facing();
        let signals = cx.signals();
        let mut partner = None;
        let mut tripped = false;
        let mut cell = facing.step(cx.position);
        for _ in 0..self.reach {
            let signal = cx.grid.signal(cell);
            let block = cx.grid.block(cell);
            if signals.reaction_key(signal) == Some(self.string) {
                tripped |= block.and_then(|block| cx.grid.blocks.flag(block, self.powered)) == Some(true);
                cell = facing.step(cell);
            } else {
                if cx.is_same_kind(cell) && signal.facing == Some(facing.get_opposite()) {
                    partner = Some(cell);
                }
                break;
            }
        }
        let attached = partner.is_some();
        let powered = attached && tripped;
        if attached == was_attached && powered == was_powered {
            return;
        }
        if let Some(block) = signals.with_flag(cx.block, self.attached, attached).and_then(|block| signals.with_flag(block, self.powered, powered)) {
            cx.set(block);
        }
        if let Some(partner) = partner {
            cx.fx.schedule(partner, 1);
        }
    }
}
