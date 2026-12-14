use atomicow::CowArc;
use chorus_block::component::stair_corner_component::StairCornerComponent;
use chorus_block::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

const STAIR_FACING: Orientation = Orientation::Indexed(
    CowArc::Static("weirdo_direction"),
    CowArc::Static(&[BlockFace::East, BlockFace::West, BlockFace::South, BlockFace::North]),
);

pub const STAIRCASE: StairCornerComponent = StairCornerComponent::new(STAIR_FACING, "upside_down_bit", "minecraft:corner");
