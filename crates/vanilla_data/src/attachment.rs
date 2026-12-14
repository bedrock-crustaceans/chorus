use crate::signal::{FACING_DIRECTION, LEVER_MOUNT, TORCH_MOUNT};
use crate::support_kind;
use chorus_block::component::attachment_component::AttachmentComponent;
use chorus_block::component::support_component::SupportFace;
use chorus_core::math::enums::block_face::BlockFace;

pub const FLOOR: AttachmentComponent = AttachmentComponent::FLOOR;
pub const TORCH: AttachmentComponent = AttachmentComponent::facing(TORCH_MOUNT);
pub const LEVER: AttachmentComponent = AttachmentComponent::facing(LEVER_MOUNT);
pub const BUTTON: AttachmentComponent = AttachmentComponent::away_from(FACING_DIRECTION);
pub const VINE: AttachmentComponent = AttachmentComponent::on_faces(
    "vine_direction_bits",
    [BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East],
    SupportFace::All,
    support_kind::CLING,
    true,
);
