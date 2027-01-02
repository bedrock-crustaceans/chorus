use atomicow::CowArc;
use chorus_block::component::stacking_component::StackingComponent;
use chorus_block::state::block_state::BlockState;

const UP_TO_FOUR: &[BlockState] = &[BlockState::Int(0), BlockState::Int(1), BlockState::Int(2), BlockState::Int(3)];

pub const CANDLES: StackingComponent = StackingComponent::counted("candles", UP_TO_FOUR);
pub const SEA_PICKLES: StackingComponent = StackingComponent::counted("cluster_count", UP_TO_FOUR);
pub const FLOWER_BED: StackingComponent = StackingComponent::counted("growth", UP_TO_FOUR);
pub const SNOW: StackingComponent = StackingComponent::counted(
    "height",
    &[
        BlockState::Int(0),
        BlockState::Int(1),
        BlockState::Int(2),
        BlockState::Int(3),
        BlockState::Int(4),
        BlockState::Int(5),
        BlockState::Int(6),
        BlockState::Int(7),
    ],
);
pub const TURTLE_EGGS: StackingComponent = StackingComponent::counted(
    "turtle_egg_count",
    &[
        BlockState::Enum(CowArc::Static("one_egg")),
        BlockState::Enum(CowArc::Static("two_egg")),
        BlockState::Enum(CowArc::Static("three_egg")),
        BlockState::Enum(CowArc::Static("four_egg")),
    ],
);
pub const FACES: StackingComponent = StackingComponent::Faces;
