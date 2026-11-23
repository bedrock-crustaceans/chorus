use super::{TickBehavior, TickContext};
use crate::block_id::AIR;
use glam::IVec3;

#[derive(Debug)]
pub struct FallingTick;

impl TickBehavior for FallingTick {
    fn tick(&self, context: &mut TickContext) {
        let air = context.world.registry().get_block_id(AIR).unwrap_or(0);
        let is_air = |context: &TickContext, pos: IVec3| context.world.get_block(pos, 0) == Some(air);
        let mut landing = context.pos + IVec3::NEG_Y;
        if !is_air(context, landing) {
            return;
        }
        while is_air(context, landing + IVec3::NEG_Y) {
            landing += IVec3::NEG_Y;
        }
        let (pos, block) = (context.pos, context.block);
        context.world.set_block(pos, 0, air);
        context.world.set_block(landing, 0, block);
    }
}
