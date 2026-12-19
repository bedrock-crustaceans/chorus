use super::devices::Contacts;
use super::reaction::SignalContext;
use crate::block::component::tripwire_component::TripwireComponent;
use crate::block::component::tripwire_hook_component::TripwireHookComponent;
use crate::core::math::enums::block_face::BlockFace;

fn set_tripwire(cx: &mut SignalContext, tripwire: &TripwireComponent, powered: bool) {
    if !cx.set_flag(&tripwire.powered, powered) {
        return;
    }
    if powered {
        cx.schedule(tripwire.recheck);
    }
    for side in BlockFace::HORIZONTAL {
        let mut cell = side.step(cx.position);
        for _ in 0..tripwire.reach {
            if cx.is_same_kind(cell) {
                cell = side.step(cell);
            } else {
                if cx.grid.signal(cell).reaction.is_some() && cx.has::<TripwireHookComponent>(cell) {
                    cx.fx.schedule(cell, 1);
                }
                break;
            }
        }
    }
}

pub fn tripwire_touched(cx: &mut SignalContext, tripwire: &TripwireComponent, contacts: Contacts) {
    if contacts.total() > 0 && cx.flag(&tripwire.powered) == Some(false) {
        set_tripwire(cx, tripwire, true);
    }
}

pub fn tripwire_scheduled(cx: &mut SignalContext, tripwire: &TripwireComponent) {
    let Some(powered) = cx.flag(&tripwire.powered) else {
        return;
    };
    let stepped_on = cx.contacts.total() > 0;
    if stepped_on != powered {
        set_tripwire(cx, tripwire, stepped_on);
    } else if stepped_on {
        cx.schedule(tripwire.recheck);
    }
}

pub fn hook_changed(cx: &mut SignalContext, _: &TripwireHookComponent) {
    cx.schedule(1);
}

pub fn hook_scheduled(cx: &mut SignalContext, hook: &TripwireHookComponent) {
    let (Some(was_attached), Some(was_powered)) = (cx.flag(&hook.attached), cx.flag(&hook.powered)) else {
        return;
    };
    let facing = cx.facing();
    let signals = cx.signals();
    let mut partner = None;
    let mut tripped = false;
    let mut cell = facing.step(cx.position);
    for _ in 0..hook.reach {
        let signal = cx.grid.signal(cell);
        let block = cx.grid.block(cell);
        if signal.reaction.is_some() && cx.has::<TripwireComponent>(cell) {
            tripped |= block.and_then(|block| cx.grid.blocks.flag(block, &hook.powered)) == Some(true);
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
    if let Some(block) = signals.with_flag(cx.block, &hook.attached, attached).and_then(|block| signals.with_flag(block, &hook.powered, powered)) {
        cx.set(block);
    }
    if let Some(partner) = partner {
        cx.fx.schedule(partner, 1);
    }
}
