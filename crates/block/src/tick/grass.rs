use super::{RandomTickBehavior, TickContext};
use crate::block_id;
use crate::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use glam::IVec3;

const SPREAD_DOWN: i32 = 3;
const SPREAD_UP: i32 = 1;
const SMOTHER_DAMPENING: i32 = 15;

#[derive(Debug)]
pub struct GrassSpreadTick {
    pub bare: &'static str,
}

impl RandomTickBehavior for GrassSpreadTick {
    fn random_tick(&self, context: &mut TickContext) {
        let above = context.pos + IVec3::Y;
        let Some(above_block) = context.world.get_block(above, 0) else { return };
        let registry = context.world.registry();
        let Some(dirt) = registry.get_block_id(self.bare) else { return };
        let dampening = registry
            .component::<LightDampeningComponent>(above_block)
            .map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening);
        let (pos, grass) = (context.pos, context.block);
        if dampening >= SMOTHER_DAMPENING {
            context.world.set_block(pos, 0, dirt);
            return;
        }
        let offset = IVec3::new(
            context.random_below(3) as i32 - 1,
            context.random_below((SPREAD_DOWN + SPREAD_UP + 1) as u32) as i32 - SPREAD_DOWN,
            context.random_below(3) as i32 - 1,
        );
        let target = pos + offset;
        let air = context.world.registry().get_block_id(block_id::AIR).unwrap_or(0);
        if context.world.get_block(target, 0) == Some(dirt) && context.world.get_block(target + IVec3::Y, 0) == Some(air) {
            context.world.set_block(target, 0, grass);
        }
    }
}
