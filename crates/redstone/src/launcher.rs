use super::reaction::SignalContext;
use crate::block::component::dispenser_component::DispenserComponent;
use crate::core::math::enums::block_face::BlockFace;

pub fn dispenser_changed(cx: &mut SignalContext, dispenser: &DispenserComponent) {
    let Some(triggered) = cx.flag(&dispenser.triggered) else {
        return;
    };
    let powered = cx.is_powered() || cx.is_powered_at(BlockFace::Up.step(cx.position));
    match (powered, triggered) {
        (true, false) => {
            cx.set_flag(&dispenser.triggered, true);
            cx.schedule(dispenser.delay);
        }
        (false, true) => {
            cx.set_flag(&dispenser.triggered, false);
        }
        _ => {}
    }
}

pub fn dispenser_scheduled(cx: &mut SignalContext, dispenser: &DispenserComponent) {
    cx.fx.launch(cx.position, cx.facing(), dispenser.dropper);
}
