use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::placement_component::PlacementComponent;
use crate::component::stacking_component::StackingComponent;
use crate::component::survival_component::{Rule, SurvivalComponent};
use crate::component::upper_half_component::UpperHalfComponent;
use crate::state::block_state::BlockState;
use crate::support::is_supported;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stacked {
    pub position: IVec3,
    pub block: BlockId,
    pub onto: BlockId,
}

pub fn stacked(registry: &BlockRegistry, block: BlockId, target: IVec3, clicked: BlockFace, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<Stacked> {
    let stacking = registry.component::<StackingComponent>(block)?;
    [target, clicked.step(target)].into_iter().find_map(|position| {
        let onto = block_at(position).filter(|&present| registry.same_block_type(present, block))?;
        let block = match stacking {
            StackingComponent::Counted { state, values } => one_more(registry, onto, state, values),
            StackingComponent::Doubled { block } if position != target || open_side(registry, onto) == Some(clicked) => registry.get_block_id(block),
            StackingComponent::Doubled { .. } => None,
            StackingComponent::Faces => another_face(registry, onto, position, clicked, &block_at),
        }?;
        Some(Stacked { position, block, onto })
    })
}

pub fn upper_half(registry: &BlockRegistry, block: BlockId) -> Option<BlockId> {
    let half = registry.component::<UpperHalfComponent>(block)?;
    let is_lower = registry.get_permutation(block)?.get_state_value(&half.state) == Some(&BlockState::Bool(false));
    is_lower.then(|| registry.with_state(block, &half.state, BlockState::Bool(true))).flatten()
}

pub fn other_half(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<IVec3> {
    let half = registry.component::<UpperHalfComponent>(block)?;
    let is_upper = |block: BlockId| match registry.get_permutation(block)?.get_state_value(&half.state) {
        Some(BlockState::Bool(upper)) => Some(*upper),
        _ => None,
    };
    let upper = is_upper(block)?;
    let other = if upper { position - IVec3::Y } else { position + IVec3::Y };
    block_at(other)
        .filter(|&found| registry.same_block_type(found, block) && is_upper(found) == Some(!upper))
        .map(|_| other)
}

pub(crate) fn first_face(registry: &BlockRegistry, block: BlockId, position: IVec3, clicked: BlockFace, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let (state, _) = faces(registry, block)?;
    let bare = registry.with_state(block, state, BlockState::Int(0))?;
    another_face(registry, bare, position, clicked, block_at)
}

fn one_more(registry: &BlockRegistry, block: BlockId, state: &str, values: &[BlockState]) -> Option<BlockId> {
    let current = registry.get_permutation(block)?.get_state_value(state)?;
    let next = values.iter().skip_while(|value| *value != current).nth(1)?;
    registry.with_state(block, state, next.clone())
}

fn open_side(registry: &BlockRegistry, block: BlockId) -> Option<BlockFace> {
    let half = &registry.component::<PlacementComponent>(block)?.turn.orientation;
    half.facing(registry.get_permutation(block)?).map(|face| face.get_opposite())
}

fn faces(registry: &BlockRegistry, block: BlockId) -> Option<(&str, &[BlockFace])> {
    match &registry.component::<SurvivalComponent>(block)?.rule {
        Rule::OnFaces { bits, faces, .. } => Some((bits.identifier(), faces)),
        _ => None,
    }
}

fn another_face(registry: &BlockRegistry, block: BlockId, position: IVec3, clicked: BlockFace, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let (state, faces) = faces(registry, block)?;
    let Some(BlockState::Int(current)) = registry.get_permutation(block)?.get_state_value(state) else {
        return None;
    };
    let wanted = clicked.get_opposite();
    let preferred = faces.iter().position(|face| *face == wanted);
    let bit = preferred.into_iter().chain(0..faces.len()).map(|index| 1 << index).find(|bit| {
        let alone = registry.with_state(block, state, BlockState::Int(*bit));
        current & bit == 0 && alone.is_some_and(|alone| is_supported(registry, alone, position, block_at))
    })?;
    registry.with_state(block, state, BlockState::Int(current | bit))
}
