use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::stem_component::StemComponent;
use crate::drape::hang;
use crate::rail::lay;
use crate::shape::{resolve, with_states};
use crate::stacking::upper_half;
use crate::state::block_state::BlockState;
use glam::IVec3;

pub fn placed_cells(registry: &BlockRegistry, block: BlockId, position: IVec3, roll: u32, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Vec<(IVec3, BlockId)> {
    if let Some(draped) = hang(registry, block, position, roll, &block_at) {
        return draped;
    }
    if let Some(grown) = grow(registry, block, position, &block_at) {
        return grown;
    }
    let shaped = resolve(registry, block, position, &block_at);
    let mut laid = lay(registry, shaped, position, false, &block_at);
    laid.extend(upper_half(registry, block).map(|upper| (position + IVec3::Y, upper)));
    laid
}

fn grow(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<Vec<(IVec3, BlockId)>> {
    let component = registry.component::<StemComponent>(block)?;
    let root = position - IVec3::Y;
    let below = block_at(root).filter(|&below| registry.same_block_type(below, block))?;
    let facing = component.facing.state();
    let turned = registry.get_permutation(below)?.get_state_value(facing)?.clone();
    let head = registry.with_state(block, facing, turned)?;
    let stem: Vec<(&str, BlockState)> = component.stem.iter().map(|(name, value)| (name.as_ref(), value.clone())).collect();
    Some(vec![(position, head), (root, with_states(registry, below, &stem)?)])
}
