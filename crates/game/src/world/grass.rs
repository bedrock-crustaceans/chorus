use crate::block::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use crate::block::component::liquid_component::LiquidComponent;
use crate::block::component::transparent_component::TransparentComponent;
use crate::block::tick::SpreadsOnto;
use crate::level::block_tick::TickCtx;
use glam::IVec3;

const SPREAD_ATTEMPTS: usize = 4;
const SPREAD_DOWN: i32 = 3;
const SPREAD_UP: i32 = 1;
const OPAQUE_DAMPENING: i32 = 15;
const DARK_BELOW: u8 = 4;
const SPREAD_ABOVE: u8 = 8;
const UNKNOWN_BRIGHTNESS: u8 = 15;

pub fn spread(tick: &mut TickCtx, spreads: &SpreadsOnto) {
    let Some(bare) = tick.registry().get_block_id(&spreads.bare) else { return };
    let (pos, covering) = (tick.pos(), tick.id());
    if !can_be_covered(tick, pos) {
        tick.set(pos, 0, bare);
        return;
    }
    if brightness(tick, pos + IVec3::Y) <= SPREAD_ABOVE {
        return;
    }
    for _ in 0..SPREAD_ATTEMPTS {
        let offset = IVec3::new(
            tick.random_below(3) as i32 - 1,
            tick.random_below((SPREAD_DOWN + SPREAD_UP + 1) as u32) as i32 - SPREAD_DOWN,
            tick.random_below(3) as i32 - 1,
        );
        let target = pos + offset;
        if tick.at(target, 0) == Some(bare) && can_be_covered(tick, target) {
            tick.set(target, 0, covering);
        }
    }
}

fn brightness(tick: &TickCtx, pos: IVec3) -> u8 {
    tick.raw_brightness(pos).unwrap_or(UNKNOWN_BRIGHTNESS)
}

fn can_be_covered(tick: &TickCtx, pos: IVec3) -> bool {
    let Some(above) = tick.at(pos + IVec3::Y, 0) else { return false };
    let registry = tick.registry();
    let dampening = registry.component::<LightDampeningComponent>(above).map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening);
    if brightness(tick, pos + IVec3::Y) < DARK_BELOW {
        return dampening < OPAQUE_DAMPENING;
    }
    if registry.component::<LiquidComponent>(above).is_some() {
        return false;
    }
    let solid = registry.component::<TransparentComponent>(above).is_none_or(|component| !component.transparent);
    !solid || dampening < OPAQUE_DAMPENING
}
