use crate::block_permutation::BlockPermutation;
use crate::component::block_component::BlockComponent;
use crate::component::support_component::{SupportFace, SupportKind};
use crate::orientation::Orientation;
use crate::state::block_state::BlockState;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    Side(BlockFace),
    Facing(Orientation),
    AwayFrom(Orientation),
    Faces { bits: &'static str, faces: [BlockFace; 4] },
}

#[derive(Clone, Debug)]
pub struct AttachmentComponent {
    pub attachment: Attachment,
    pub need: Option<SupportFace>,
    pub kind: Option<SupportKind>,
    pub hangs: bool,
}

impl BlockComponent for AttachmentComponent {}

impl AttachmentComponent {
    pub const FLOOR: Self = Self::side(BlockFace::Down);

    pub const fn new(attachment: Attachment) -> Self {
        Self {
            attachment,
            need: None,
            kind: None,
            hangs: false,
        }
    }

    pub const fn side(face: BlockFace) -> Self {
        Self::new(Attachment::Side(face))
    }

    pub const fn facing(orientation: Orientation) -> Self {
        Self::new(Attachment::Facing(orientation))
    }

    pub const fn away_from(orientation: Orientation) -> Self {
        Self::new(Attachment::AwayFrom(orientation))
    }

    pub const fn on_faces(bits: &'static str, faces: [BlockFace; 4], need: SupportFace, kind: SupportKind, hangs: bool) -> Self {
        Self {
            attachment: Attachment::Faces { bits, faces },
            need: Some(need),
            kind: Some(kind),
            hangs,
        }
    }

    pub fn side_of(&self, permutation: &BlockPermutation) -> Option<BlockFace> {
        match self.attachment {
            Attachment::Side(face) => Some(face),
            Attachment::Facing(orientation) => orientation.facing(permutation),
            Attachment::AwayFrom(orientation) => orientation.facing(permutation).map(|face| face.get_opposite()),
            Attachment::Faces { .. } => None,
        }
    }

    pub fn face_bits(&self, permutation: &BlockPermutation) -> Option<i32> {
        let Attachment::Faces { bits, .. } = self.attachment else { return None };
        match permutation.get_states().get(bits) {
            Some(BlockState::Int(value)) => Some(*value),
            _ => None,
        }
    }
}
