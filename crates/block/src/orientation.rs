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

    pub fn state(&self) -> &str {
        match self {
            Orientation::Indexed(state, _) | Orientation::Named(state, _) => state,
        }
    }
}
