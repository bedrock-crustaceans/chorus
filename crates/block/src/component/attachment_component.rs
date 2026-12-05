use crate::block_permutation::BlockPermutation;
use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    Side(BlockFace),
    Facing(Orientation),
    AwayFrom(Orientation),
}

#[derive(Clone, Copy, Debug)]
pub struct AttachmentComponent {
    pub attachment: Attachment,
}

impl BlockComponent for AttachmentComponent {}

impl AttachmentComponent {
    pub const FLOOR: Self = Self::side(BlockFace::Down);

    pub const fn side(face: BlockFace) -> Self {
        Self { attachment: Attachment::Side(face) }
    }

    pub const fn facing(orientation: Orientation) -> Self {
        Self {
            attachment: Attachment::Facing(orientation),
        }
    }

    pub const fn away_from(orientation: Orientation) -> Self {
        Self {
            attachment: Attachment::AwayFrom(orientation),
        }
    }

    pub fn side_of(&self, permutation: &BlockPermutation) -> Option<BlockFace> {
        match self.attachment {
            Attachment::Side(face) => Some(face),
            Attachment::Facing(orientation) => orientation.facing(permutation),
            Attachment::AwayFrom(orientation) => orientation.facing(permutation).map(|face| face.get_opposite()),
        }
    }
}
