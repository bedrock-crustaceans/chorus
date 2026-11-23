use super::{RandomTickBehavior, TickContext};
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use glam::IVec3;

const SPREAD_DOWN: i32 = 3;
const SPREAD_UP: i32 = 1;

#[derive(Debug)]
pub struct GrassSpreadTick {
    pub bare: &'static str,
}

fn lets_light_through(identifier: &str, plant: bool) -> bool {
    plant
        || identifier == block_id::AIR
        || identifier == block_id::WATER
        || identifier == block_id::FLOWING_WATER
        || identifier == block_id::SNOW_LAYER
        || identifier.ends_with("_leaves")
        || identifier.contains("glass")
}

impl RandomTickBehavior for GrassSpreadTick {
    fn random_tick(&self, context: &mut TickContext) {
        let above = context.pos + IVec3::Y;
        let Some(above_block) = context.world.get_block(above, 0) else { return };
        let registry = context.world.registry();
        let Some(covering) = registry.get_permutation(above_block).map(|permutation| permutation.get_identifier()) else {
            return;
        };
        let Some(dirt) = registry.get_block_id(self.bare) else { return };
        let covered_by_plant = registry
            .component::<BlockMechanicComponent>(above_block)
            .is_some_and(|component| component.mechanic == BlockMechanic::SupportedPlant);
        let (pos, grass) = (context.pos, context.block);
        if !lets_light_through(covering, covered_by_plant) {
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
