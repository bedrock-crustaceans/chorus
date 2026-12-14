use super::{RandomTickBehavior, TickContext};
use crate::BlockId;
use crate::component::fluid_component::FluidComponent;
use crate::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use crate::component::transparent_component::TransparentComponent;
use glam::IVec3;

const SPREAD_ATTEMPTS: usize = 4;
const SPREAD_DOWN: i32 = 3;
const SPREAD_UP: i32 = 1;
const OPAQUE_DAMPENING: i32 = 15;
const DARK_BELOW: u8 = 4;
const SPREAD_ABOVE: u8 = 8;
const UNKNOWN_BRIGHTNESS: u8 = 15;

#[derive(Debug)]
pub struct GrassSpreadTick {
    pub bare: &'static str,
}

impl RandomTickBehavior for GrassSpreadTick {
    fn random_tick(&self, context: &mut TickContext) {
        let registry = context.world.registry();
        let Some(dirt) = registry.get_block_id(self.bare) else { return };
        let (pos, grass) = (context.pos, context.block);
        if !can_be_grass(context, pos) {
            context.world.set_block(pos, 0, dirt.raw());
            return;
        }
        if brightness(context, pos + IVec3::Y) <= SPREAD_ABOVE {
            return;
        }
        for _ in 0..SPREAD_ATTEMPTS {
            let offset = IVec3::new(
                context.random_below(3) as i32 - 1,
                context.random_below((SPREAD_DOWN + SPREAD_UP + 1) as u32) as i32 - SPREAD_DOWN,
                context.random_below(3) as i32 - 1,
            );
            let target = pos + offset;
            if context.world.get_block(target, 0) == Some(dirt.raw()) && can_be_grass(context, target) {
                context.world.set_block(target, 0, grass);
            }
        }
    }
}

fn brightness(context: &TickContext, pos: IVec3) -> u8 {
    context.world.raw_brightness(pos).unwrap_or(UNKNOWN_BRIGHTNESS)
}

fn can_be_grass(context: &TickContext, pos: IVec3) -> bool {
    let Some(above) = context.world.get_block(pos + IVec3::Y, 0) else { return false };
    let registry = context.world.registry();
    let dampening = registry
        .component::<LightDampeningComponent>(BlockId(above))
        .map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening);
    if brightness(context, pos + IVec3::Y) < DARK_BELOW {
        return dampening < OPAQUE_DAMPENING;
    }
    if registry.component::<FluidComponent>(BlockId(above)).is_some() {
        return false;
    }
    let solid = registry.component::<TransparentComponent>(BlockId(above)).is_none_or(|component| !component.transparent);
    !solid || dampening < OPAQUE_DAMPENING
}
