use super::reaction::{SignalContext, SignalReaction};
use crate::core::math::enums::block_face::BlockFace;

pub const HOPPER_INTERVAL: i64 = 8;

#[derive(Debug)]
pub struct TransferItems {
    pub locked: &'static str,
    pub interval: i64,
}

impl SignalReaction for TransferItems {
    fn input_changed(&self, cx: &mut SignalContext) {
        let Some(was_locked) = cx.flag(self.locked) else {
            return;
        };
        let locked = cx.is_powered();
        if locked != was_locked {
            cx.set_flag(self.locked, locked);
        }
        if !locked {
            cx.fx.schedule_aligned(cx.position, self.interval);
        }
    }

    fn scheduled(&self, cx: &mut SignalContext) {
        let Some(was_locked) = cx.flag(self.locked) else {
            return;
        };
        let position = cx.position;
        if cx.is_powered() {
            if !was_locked {
                cx.set_flag(self.locked, true);
            }
            return;
        }
        let facing = cx.facing();
        cx.fx.move_item(position, facing.step(position), facing.get_opposite());
        cx.fx.move_item(BlockFace::Up.step(position), position, BlockFace::Up);
        cx.fx.collect(position);
        cx.fx.schedule_aligned(position, self.interval);
    }
}
