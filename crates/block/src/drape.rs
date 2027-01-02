use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::drape_component::{DRAPE_NONE, DRAPE_SHORT, DRAPE_TALL, DrapeComponent};
use crate::component::support_component::SupportFace;
use crate::shape::with_states;
use crate::state::block_state::BlockState;
use crate::support::anchor_holds;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

struct Drape<'a, F> {
    registry: &'a BlockRegistry,
    component: &'a DrapeComponent,
    block: BlockId,
    block_at: F,
}

impl<F: Fn(IVec3) -> Option<BlockId>> Drape<'_, F> {
    fn clings(&self, cell: IVec3, side: BlockFace) -> bool {
        (self.block_at)(side.step(cell)).is_some_and(|wall| anchor_holds(self.registry, Some(SupportFace::All), Some(&self.component.clings_to), wall, side.get_opposite()))
    }

    fn is_upper(&self, block: BlockId) -> bool {
        self.registry.get_permutation(block).and_then(|permutation| permutation.get_state_value(&self.component.upper)) == Some(&BlockState::Bool(true))
    }

    fn half(&self, cell: IVec3, upper: bool) -> Option<BlockId> {
        (self.block_at)(cell).filter(|&other| self.registry.same_block_type(other, self.block) && self.is_upper(other) == upper)
    }

    fn hangs(&self, block: BlockId, side: &str) -> bool {
        let value = self.registry.get_permutation(block).and_then(|permutation| permutation.get_state_value(side));
        matches!(value, Some(BlockState::Enum(length)) if length.as_ref() != DRAPE_NONE)
    }

    fn with_sides(&self, upper: bool, side: impl Fn(usize, &str, BlockFace) -> &'static str) -> Option<BlockId> {
        let sides = self
            .component
            .sides
            .iter()
            .enumerate()
            .map(|(index, (state, face))| (state.as_ref(), BlockState::from(side(index, state, *face))));
        let states: Vec<(&str, BlockState)> = sides.chain([(self.component.upper.as_ref(), BlockState::Bool(upper))]).collect();
        with_states(self.registry, self.block, &states)
    }

    fn is_bare(&self, block: BlockId) -> bool {
        !self.component.sides.iter().any(|(state, _)| self.hangs(block, state))
    }
}

pub fn hang(registry: &BlockRegistry, block: BlockId, position: IVec3, roll: u32, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<Vec<(IVec3, BlockId)>> {
    let component = registry.component::<DrapeComponent>(block)?;
    let drape = Drape { registry, component, block, block_at };
    let above = position + IVec3::Y;
    let has_room = (drape.block_at)(above) == Some(registry.air());
    let rises = |index: usize, face: BlockFace| has_room && roll >> index & 1 == 1 && drape.clings(position, face) && drape.clings(above, face);
    let lower = drape.with_sides(false, |index, _, face| match drape.clings(position, face) {
        false => DRAPE_NONE,
        true if rises(index, face) => DRAPE_TALL,
        true => DRAPE_SHORT,
    })?;
    let upper = drape.with_sides(true, |index, _, face| if rises(index, face) { DRAPE_SHORT } else { DRAPE_NONE })?;
    let upper = (!drape.is_bare(upper)).then_some((above, upper));
    Some([(position, lower)].into_iter().chain(upper).collect())
}

pub fn rehang(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let component = registry.component::<DrapeComponent>(block)?;
    let drape = Drape { registry, component, block, block_at };
    if drape.is_upper(block) {
        let below = drape.half(position - IVec3::Y, false)?;
        let upper = drape.with_sides(true, |_, state, face| {
            if drape.hangs(block, state) && drape.hangs(below, state) && drape.clings(position, face) {
                DRAPE_SHORT
            } else {
                DRAPE_NONE
            }
        })?;
        return (!drape.is_bare(upper)).then_some(upper);
    }
    let above = position + IVec3::Y;
    let upper = drape.half(above, true);
    drape.with_sides(false, |_, state, face| match drape.clings(position, face) {
        false => DRAPE_NONE,
        true if upper.is_some_and(|upper| drape.hangs(upper, state)) && drape.clings(above, face) => DRAPE_TALL,
        true => DRAPE_SHORT,
    })
}
