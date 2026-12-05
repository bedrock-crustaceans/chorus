use super::reaction::{SignalContext, SignalReaction};
use crate::core::math::enums::block_face::BlockFace;

pub const LAUNCH_DELAY: i64 = 4;

#[derive(Debug)]
pub struct LaunchOnRisingEdge {
    pub triggered: &'static str,
    pub delay: i64,
    pub dropper: bool,
}

impl SignalReaction for LaunchOnRisingEdge {
    fn input_changed(&self, cx: &mut SignalContext) {
        let Some(triggered) = cx.flag(self.triggered) else {
            return;
        };
        let powered = cx.is_powered() || cx.is_powered_at(BlockFace::Up.step(cx.position));
        match (powered, triggered) {
            (true, false) => {
                cx.set_flag(self.triggered, true);
                cx.schedule(self.delay);
            }
            (false, true) => {
                cx.set_flag(self.triggered, false);
            }
            _ => {}
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        cx.fx.launch(cx.position, cx.facing(), self.dropper);
    }
}
