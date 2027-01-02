use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::drying_component::{Dried, DryingComponent, Wetness};
use crate::component::liquid_component::LiquidComponent;
use crate::component::liquid_detection_component::LiquidType;
use crate::state::block_state::BlockState;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

const LAYERS: usize = 2;

pub fn has_water(registry: &BlockRegistry, position: IVec3, block_at: impl Fn(IVec3, usize) -> Option<BlockId>) -> bool {
    (0..LAYERS)
        .filter_map(|layer| registry.component::<LiquidComponent>(block_at(position, layer)?))
        .any(|liquid| liquid.liquid_type == LiquidType::WATER)
}

fn stays_alive(registry: &BlockRegistry, needs: Wetness, position: IVec3, block_at: impl Fn(IVec3, usize) -> Option<BlockId>) -> bool {
    let beside = || BlockFace::ALL.into_iter().map(|face| face.step(position));
    if has_water(registry, position, &block_at) {
        return true;
    }
    match needs {
        Wetness::Submerged => false,
        Wetness::Touching => beside().any(|cell| has_water(registry, cell, &block_at)),
        Wetness::TouchingOrBuried => beside().any(|cell| has_water(registry, cell, &block_at)) || !beside().any(|cell| block_at(cell, 0) == Some(registry.air())),
    }
}

pub fn dried(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3, usize) -> Option<BlockId>) -> Option<BlockId> {
    let component = registry.component::<DryingComponent>(block)?;
    let alive = stays_alive(registry, component.needs, position, block_at);
    match &component.dried {
        Dried::State(state) => registry.with_state(block, state, BlockState::Bool(!alive)),
        Dried::Block(_) if alive => Some(block),
        Dried::Block(dead) => {
            let states: Vec<(&str, BlockState)> = registry.get_permutation(block)?.get_states().iter().map(|(name, value)| (name.as_ref(), value.clone())).collect();
            registry.get_block_id_with_states(dead, &states)
        }
    }
}
