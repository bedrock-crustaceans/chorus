use crate::orientation::{CARDINAL, HANGING, STAIR_FACING};
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::component::connection_component::ConnectionId;
use chorus_block::component::drape_component::DrapeComponent;
use chorus_block::component::gate_component::GateComponent;
use chorus_block::component::rail_component::RailComponent;
use chorus_block::component::spike_component::SpikeComponent;
use chorus_block::component::stair_corner_component::StairCornerComponent;
use chorus_block::component::stem_component::StemComponent;
use chorus_block::state::block_state::BlockState;
use chorus_core::math::enums::block_face::BlockFace;

pub const STAIRCASE: StairCornerComponent = StairCornerComponent::new(STAIR_FACING, "upside_down_bit", "minecraft:corner");
pub const SPIKE: SpikeComponent = SpikeComponent::new(HANGING, "dripstone_thickness");
pub const GATE: GateComponent = GateComponent::new(CARDINAL, "in_wall_bit", ConnectionId::WALL);
pub const RAIL: RailComponent = RailComponent::new("rail_direction", true);
pub const STRAIGHT_RAIL: RailComponent = RailComponent::new("rail_direction", false);
pub const DRIPLEAF: StemComponent = StemComponent::new(
    CARDINAL,
    &[
        (CowArc::Static("big_dripleaf_head"), BlockState::Bool(false)),
        (CowArc::Static("big_dripleaf_tilt"), BlockState::Enum(CowArc::Static("none"))),
    ],
);
pub const PALE_MOSS: DrapeComponent = DrapeComponent::new(
    &[
        (CowArc::Static("pale_moss_carpet_side_north"), BlockFace::North),
        (CowArc::Static("pale_moss_carpet_side_east"), BlockFace::East),
        (CowArc::Static("pale_moss_carpet_side_south"), BlockFace::South),
        (CowArc::Static("pale_moss_carpet_side_west"), BlockFace::West),
    ],
    "upper_block_bit",
    support_kind::MULTIFACE,
);
