use crate::block_permutation::BlockPermutation;
use crate::state::block_state::BlockState;
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Orientation {
    Indexed(CowArc<'static, str>, CowArc<'static, [BlockFace]>),
    Named(CowArc<'static, str>, CowArc<'static, [(CowArc<'static, str>, BlockFace)]>),
}

impl Orientation {
    pub fn facing(&self, permutation: &BlockPermutation) -> Option<BlockFace> {
        self.face_of(permutation.get_state_value(self.state())?)
    }

    pub fn face_of(&self, value: &BlockState) -> Option<BlockFace> {
        match (self, value) {
            (Orientation::Indexed(_, faces), BlockState::Int(index)) => faces.get(usize::try_from(*index).ok()?).copied(),
            (Orientation::Indexed(_, faces), BlockState::Bool(value)) => faces.get(*value as usize).copied(),
            (Orientation::Named(_, table), BlockState::Enum(value)) => table.iter().find(|(name, _)| name.as_ref() == value.as_ref()).map(|(_, face)| *face),
            _ => None,
        }
    }

    pub fn value_for(&self, face: BlockFace, nth: usize, current: &BlockState) -> Option<BlockState> {
        match self {
            Orientation::Indexed(_, faces) => {
                let index = faces.iter().position(|candidate| *candidate == face)?;
                match current {
                    BlockState::Bool(_) => (index < 2).then_some(BlockState::Bool(index == 1)),
                    _ => Some(BlockState::Int(i32::try_from(index).ok()?)),
                }
            }
            Orientation::Named(_, table) => {
                let mut candidates = table.iter().filter(|(_, candidate)| *candidate == face).map(|(name, _)| name);
                let first = candidates.next()?;
                let picked = if nth == 0 { first } else { candidates.nth(nth - 1).unwrap_or(first) };
                Some(BlockState::Enum(picked.clone()))
            }
        }
    }

    pub fn faces(&self) -> Vec<BlockFace> {
        match self {
            Orientation::Indexed(_, faces) => faces.to_vec(),
            Orientation::Named(_, table) => table.iter().map(|(_, face)| *face).collect(),
        }
    }

    pub fn state(&self) -> &str {
        match self {
            Orientation::Indexed(state, _) | Orientation::Named(state, _) => state,
        }
    }
}
