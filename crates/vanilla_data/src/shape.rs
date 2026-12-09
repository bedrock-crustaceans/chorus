use chorus_block::component::shape_component::{NOT_JOINABLE, ShapeComponent};
use chorus_block::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

const FENCE: &str = "fence";
const NETHER_BRICK_FENCE: &str = "nether_brick_fence";
const THIN_FENCE: &str = "thin_fence";
const STAIRS: &str = "stairs";

const CONNECTIONS: &[(BlockFace, &str)] = &[
    (BlockFace::North, "minecraft:connection_north"),
    (BlockFace::East, "minecraft:connection_east"),
    (BlockFace::South, "minecraft:connection_south"),
    (BlockFace::West, "minecraft:connection_west"),
];

const GATE_FACING: Orientation = Orientation::Named(
    "minecraft:cardinal_direction",
    &[("south", BlockFace::South), ("west", BlockFace::West), ("north", BlockFace::North), ("east", BlockFace::East)],
);

const STAIR_FACING: Orientation = Orientation::Indexed("weirdo_direction", &[BlockFace::East, BlockFace::West, BlockFace::South, BlockFace::North]);

pub const WOODEN_FENCE: ShapeComponent = ShapeComponent::joins(FENCE, CONNECTIONS, &[FENCE], true);
pub const NETHER_FENCE: ShapeComponent = ShapeComponent::joins(NETHER_BRICK_FENCE, CONNECTIONS, &[NETHER_BRICK_FENCE], true);
pub const PANE: ShapeComponent = ShapeComponent::joins(THIN_FENCE, CONNECTIONS, &[THIN_FENCE], true);
pub const FENCE_GATE: ShapeComponent = ShapeComponent::passive_across(FENCE, GATE_FACING);
pub const STAIRCASE: ShapeComponent = ShapeComponent::corners(STAIRS, STAIR_FACING, "upside_down_bit", "minecraft:corner");
pub const NEVER_JOINED: ShapeComponent = ShapeComponent::passive(NOT_JOINABLE);
