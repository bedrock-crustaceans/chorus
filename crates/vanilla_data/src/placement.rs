use crate::orientation::{
    ATTACHMENT, BLOCK_FACE, CARDINAL, CORAL_FAN_AXIS, DIRECTION, FACING_DIRECTION, FRONT_AND_TOP, HANGING, HINGE_DIRECTION, LEVER_MOUNT, LOOK_DIRECTION, PILLAR_AXIS, PISTON_FACING, RAIL_AXIS,
    ROTATION, STAIR_FACING, TORCH_MOUNT, UPSIDE_DOWN, VERTICAL_HALF, WALL_CORAL_DIRECTION,
};
use chorus_block::component::placed_state_component::PlacedStateComponent;
use chorus_block::component::placement_component::{Facing, PlacementComponent, Tilt, Turn};
use chorus_block::component::upper_half_component::UpperHalfComponent;
use chorus_block::state::block_state::BlockState;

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

pub const JIGSAW: PlacementComponent = PlacementComponent::pair(
    Turn {
        orientation: FACING_DIRECTION,
        facing: Facing::TowardPlayer(Tilt::Height),
    },
    Turn {
        orientation: ROTATION,
        facing: Facing::SpunWithPlayer,
    },
);

pub const OBSERVER: PlacementComponent = PlacementComponent::new(LOOK_DIRECTION, Facing::TowardPlayer(Tilt::InvertedHeight));

pub const HOPPER: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::TowardClickedSideOrDown);

pub const FRAME: PlacementComponent = BUTTON;

pub const CRYSTAL_CLUSTER: PlacementComponent = PlacementComponent::new(BLOCK_FACE, Facing::ClickedFace);

pub const COCOA: PlacementComponent = PlacementComponent::new(DIRECTION, Facing::TowardClickedSide).into_empty_cell();

pub const LANTERN: PlacementComponent = PlacementComponent::new(HANGING, Facing::TowardClickedOrSupported);

pub const FACING_PLAYER: PlacementComponent = PlacementComponent::new(CARDINAL, Facing::TowardPlayer(Tilt::Flat));

pub const DIRECTION_FACING_PLAYER: PlacementComponent = PlacementComponent::new(DIRECTION, Facing::TowardPlayer(Tilt::Flat));

pub const CHEMISTRY_TABLE: PlacementComponent = PlacementComponent::new(DIRECTION, Facing::AwayFromPlayer);

pub const GLAZED_TERRACOTTA: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::TowardPlayer(Tilt::Flat));

pub const ANVIL: PlacementComponent = PlacementComponent::new(CARDINAL, Facing::LeftOfPlayer);

pub const PILLAR: PlacementComponent = PlacementComponent::new(PILLAR_AXIS, Facing::ClickedFace);

pub const SLAB: PlacementComponent = PlacementComponent::new(VERTICAL_HALF, Facing::ClickedHalf);

pub const STAIRS: PlacementComponent = PlacementComponent::pair(
    Turn {
        orientation: STAIR_FACING,
        facing: Facing::AwayFromPlayer,
    },
    Turn {
        orientation: UPSIDE_DOWN,
        facing: Facing::ClickedHalf,
    },
);

pub const TRAPDOOR: PlacementComponent = PlacementComponent::pair(
    Turn {
        orientation: HINGE_DIRECTION,
        facing: Facing::AwayFromPlayer,
    },
    Turn {
        orientation: UPSIDE_DOWN,
        facing: Facing::ClickedHalf,
    },
);

pub const ROD: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::ClickedFace);

pub const END_ROD: PlacementComponent = PlacementComponent::new(PISTON_FACING, Facing::ClickedFaceOrAgainstItself);

pub const HEAD: PlacementComponent = PlacementComponent::new(FACING_DIRECTION, Facing::ClickedFaceExceptDown);

pub const CRAFTER: PlacementComponent = PlacementComponent::new(FRONT_AND_TOP, Facing::TowardPlayer(Tilt::Height));

pub const BELL: PlacementComponent = PlacementComponent::pair(
    Turn {
        orientation: ATTACHMENT,
        facing: Facing::ClickedFaceOrSpan,
    },
    Turn {
        orientation: DIRECTION,
        facing: Facing::ClickedSideOrTowardPlayer,
    },
);

pub const GRINDSTONE: PlacementComponent = PlacementComponent::pair(
    Turn {
        orientation: ATTACHMENT,
        facing: Facing::ClickedFace,
    },
    Turn {
        orientation: DIRECTION,
        facing: Facing::ClickedSideOrTowardPlayer,
    },
);

pub const SHELF_MUSHROOM: PlacementComponent = PlacementComponent::new(CARDINAL, Facing::ClickedSide);

pub const CORAL_FAN: PlacementComponent = PlacementComponent::new(CORAL_FAN_AXIS, Facing::AlongPlayer);

pub const CORAL_WALL_FAN: PlacementComponent = PlacementComponent::new(WALL_CORAL_DIRECTION, Facing::ClickedSide);

pub const RAIL: PlacementComponent = PlacementComponent::new(RAIL_AXIS, Facing::AlongPlayer);

pub const SPIKE: PlacementComponent = LANTERN;

pub const KEPT_LEAVES: PlacedStateComponent = PlacedStateComponent::new("persistent_bit", BlockState::Bool(true));

pub const DRIPLEAF_HEAD: PlacedStateComponent = PlacedStateComponent::new("big_dripleaf_head", BlockState::Bool(true));

pub const TWO_TALL: UpperHalfComponent = UpperHalfComponent::new("upper_block_bit");
