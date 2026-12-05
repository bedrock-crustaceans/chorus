use crate::signal::{FACING_DIRECTION, LEVER_MOUNT, TORCH_MOUNT};
use chorus_block::component::attachment_component::AttachmentComponent;

pub const FLOOR: AttachmentComponent = AttachmentComponent::FLOOR;
pub const TORCH: AttachmentComponent = AttachmentComponent::facing(TORCH_MOUNT);
pub const LEVER: AttachmentComponent = AttachmentComponent::facing(LEVER_MOUNT);
pub const BUTTON: AttachmentComponent = AttachmentComponent::away_from(FACING_DIRECTION);
