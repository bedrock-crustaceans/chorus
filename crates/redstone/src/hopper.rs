use super::reaction::SignalContext;
use crate::block::component::hopper_component::HopperComponent;
use crate::core::math::enums::block_face::BlockFace;

pub fn hopper_changed(cx: &mut SignalContext, hopper: &HopperComponent) {
    let Some(was_locked) = cx.flag(hopper.locked) else {
        return;
    };
    let locked = cx.is_powered();
    if locked != was_locked {
        cx.set_flag(hopper.locked, locked);
    }
    if !locked {
        cx.fx.schedule_aligned(cx.position, hopper.interval);
    }
}

pub fn hopper_scheduled(cx: &mut SignalContext, hopper: &HopperComponent) {
    let Some(was_locked) = cx.flag(hopper.locked) else {
        return;
    };
    let position = cx.position;
    if cx.is_powered() {
        if !was_locked {
            cx.set_flag(hopper.locked, true);
        }
        return;
    }
    let facing = cx.facing();
    cx.fx.move_item(position, facing.step(position), facing.get_opposite());
    cx.fx.move_item(BlockFace::Up.step(position), position, BlockFace::Up);
    cx.fx.collect(position);
    cx.fx.schedule_aligned(position, hopper.interval);
}
