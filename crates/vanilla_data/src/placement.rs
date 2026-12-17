use crate::orientation::{BLOCK_FACE, CARDINAL, DIRECTION, FACING_DIRECTION, HANGING, LEVER_MOUNT, LOOK_DIRECTION, PISTON_FACING, TORCH_MOUNT};
use chorus_block::component::placement_component::{Facing, PlacementComponent, Tilt};

pub const TORCH: PlacementComponent = PlacementComponent::new(TORCH_MOUNT, Facing::TowardClicked);

pub const LEVER: PlacementComponent = PlacementComponent::new(LEVER_MOUNT, Facing::TowardClickedAlongPlayer);

pub const BUTTON: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::ClickedFace);

pub const LADDER: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::ClickedSideOrAnySupportedSide);

pub const TRIPWIRE_HOOK: PlacementComponent = PlacementComponent::new(DIRECTION, Facing::ClickedSide);

pub const DIODE: PlacementComponent = PlacementComponent::new(CARDINAL, Facing::TowardPlayer(Tilt::Flat));

pub const CHEST: PlacementComponent = DIODE;

pub const BARREL: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::TowardPlayer(Tilt::Pitch));

pub const PISTON: PlacementComponent = PlacementComponent::new(PISTON_FACING, Facing::TowardPlayer(Tilt::Height));

pub const LAUNCHER: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::TowardPlayer(Tilt::Height));

pub const OBSERVER: PlacementComponent = PlacementComponent::new(LOOK_DIRECTION, Facing::TowardPlayer(Tilt::InvertedHeight));

pub const HOPPER: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::TowardClickedSideOrDown);

pub const FRAME: PlacementComponent = BUTTON;

pub const CRYSTAL_CLUSTER: PlacementComponent = PlacementComponent::new(BLOCK_FACE, Facing::ClickedFace);

pub const COCOA: PlacementComponent = PlacementComponent::new(DIRECTION, Facing::TowardClickedSide).into_empty_cell();

pub const LANTERN: PlacementComponent = PlacementComponent::new(HANGING, Facing::TowardClickedOrSupported);
