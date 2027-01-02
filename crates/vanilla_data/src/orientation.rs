use atomicow::CowArc;
use chorus_block::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

const ALL_FACES: &[BlockFace] = &[BlockFace::Down, BlockFace::Up, BlockFace::North, BlockFace::South, BlockFace::West, BlockFace::East];
const HORIZONTAL_FACES: &[BlockFace] = &[BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East];
const PISTON_FACES: &[BlockFace] = &[BlockFace::Down, BlockFace::Up, BlockFace::South, BlockFace::North, BlockFace::East, BlockFace::West];

pub const FACING_DIRECTION: Orientation = Orientation::Indexed(CowArc::Static("facing_direction"), CowArc::Static(ALL_FACES));
pub const PISTON_FACING: Orientation = Orientation::Indexed(CowArc::Static("facing_direction"), CowArc::Static(PISTON_FACES));
pub const CARDINAL: Orientation = Orientation::Named(
    CowArc::Static("minecraft:cardinal_direction"),
    CowArc::Static(&[
        (CowArc::Static("south"), BlockFace::South),
        (CowArc::Static("west"), BlockFace::West),
        (CowArc::Static("north"), BlockFace::North),
        (CowArc::Static("east"), BlockFace::East),
    ]),
);
pub const TORCH_MOUNT: Orientation = Orientation::Named(
    CowArc::Static("torch_facing_direction"),
    CowArc::Static(&[
        (CowArc::Static("top"), BlockFace::Down),
        (CowArc::Static("north"), BlockFace::North),
        (CowArc::Static("south"), BlockFace::South),
        (CowArc::Static("west"), BlockFace::West),
        (CowArc::Static("east"), BlockFace::East),
        (CowArc::Static("unknown"), BlockFace::Down),
    ]),
);
pub const LEVER_MOUNT: Orientation = Orientation::Named(
    CowArc::Static("lever_direction"),
    CowArc::Static(&[
        (CowArc::Static("down_east_west"), BlockFace::Up),
        (CowArc::Static("down_north_south"), BlockFace::Up),
        (CowArc::Static("up_east_west"), BlockFace::Down),
        (CowArc::Static("up_north_south"), BlockFace::Down),
        (CowArc::Static("east"), BlockFace::West),
        (CowArc::Static("west"), BlockFace::East),
        (CowArc::Static("north"), BlockFace::South),
        (CowArc::Static("south"), BlockFace::North),
    ]),
);
pub const LOOK_DIRECTION: Orientation = Orientation::Named(
    CowArc::Static("minecraft:facing_direction"),
    CowArc::Static(&[
        (CowArc::Static("down"), BlockFace::Down),
        (CowArc::Static("up"), BlockFace::Up),
        (CowArc::Static("north"), BlockFace::North),
        (CowArc::Static("south"), BlockFace::South),
        (CowArc::Static("west"), BlockFace::West),
        (CowArc::Static("east"), BlockFace::East),
    ]),
);
pub const DIRECTION: Orientation = Orientation::Indexed(CowArc::Static("direction"), CowArc::Static(HORIZONTAL_FACES));
pub const ROTATION: Orientation = Orientation::Indexed(CowArc::Static("rotation"), CowArc::Static(HORIZONTAL_FACES));
pub const HANGING: Orientation = Orientation::Indexed(CowArc::Static("hanging"), CowArc::Static(&[BlockFace::Down, BlockFace::Up]));
pub const BLOCK_FACE: Orientation = Orientation::Named(
    CowArc::Static("minecraft:block_face"),
    CowArc::Static(&[
        (CowArc::Static("down"), BlockFace::Down),
        (CowArc::Static("up"), BlockFace::Up),
        (CowArc::Static("north"), BlockFace::North),
        (CowArc::Static("south"), BlockFace::South),
        (CowArc::Static("west"), BlockFace::West),
        (CowArc::Static("east"), BlockFace::East),
    ]),
);
pub const PILLAR_AXIS: Orientation = Orientation::Named(
    CowArc::Static("pillar_axis"),
    CowArc::Static(&[
        (CowArc::Static("y"), BlockFace::Up),
        (CowArc::Static("y"), BlockFace::Down),
        (CowArc::Static("z"), BlockFace::North),
        (CowArc::Static("z"), BlockFace::South),
        (CowArc::Static("x"), BlockFace::West),
        (CowArc::Static("x"), BlockFace::East),
    ]),
);
pub const VERTICAL_HALF: Orientation = Orientation::Named(
    CowArc::Static("minecraft:vertical_half"),
    CowArc::Static(&[(CowArc::Static("bottom"), BlockFace::Down), (CowArc::Static("top"), BlockFace::Up)]),
);
pub const ATTACHMENT: Orientation = Orientation::Named(
    CowArc::Static("attachment"),
    CowArc::Static(&[
        (CowArc::Static("standing"), BlockFace::Up),
        (CowArc::Static("hanging"), BlockFace::Down),
        (CowArc::Static("side"), BlockFace::North),
        (CowArc::Static("side"), BlockFace::South),
        (CowArc::Static("side"), BlockFace::West),
        (CowArc::Static("side"), BlockFace::East),
        (CowArc::Static("multiple"), BlockFace::North),
        (CowArc::Static("multiple"), BlockFace::South),
        (CowArc::Static("multiple"), BlockFace::West),
        (CowArc::Static("multiple"), BlockFace::East),
    ]),
);
pub const FRONT_AND_TOP: Orientation = Orientation::Named(
    CowArc::Static("orientation"),
    CowArc::Static(&[
        (CowArc::Static("north_up"), BlockFace::North),
        (CowArc::Static("south_up"), BlockFace::South),
        (CowArc::Static("west_up"), BlockFace::West),
        (CowArc::Static("east_up"), BlockFace::East),
        (CowArc::Static("up_north"), BlockFace::Up),
        (CowArc::Static("up_east"), BlockFace::Up),
        (CowArc::Static("up_south"), BlockFace::Up),
        (CowArc::Static("up_west"), BlockFace::Up),
        (CowArc::Static("down_north"), BlockFace::Down),
        (CowArc::Static("down_east"), BlockFace::Down),
        (CowArc::Static("down_south"), BlockFace::Down),
        (CowArc::Static("down_west"), BlockFace::Down),
    ]),
);
pub const STAIR_FACING: Orientation = Orientation::Indexed(
    CowArc::Static("weirdo_direction"),
    CowArc::Static(&[BlockFace::East, BlockFace::West, BlockFace::South, BlockFace::North]),
);
pub const UPSIDE_DOWN: Orientation = Orientation::Indexed(CowArc::Static("upside_down_bit"), CowArc::Static(&[BlockFace::Down, BlockFace::Up]));
pub const HINGE_DIRECTION: Orientation = Orientation::Indexed(CowArc::Static("direction"), CowArc::Static(&[BlockFace::West, BlockFace::East, BlockFace::North, BlockFace::South]));
pub const WALL_CORAL_DIRECTION: Orientation = Orientation::Indexed(
    CowArc::Static("coral_direction"),
    CowArc::Static(&[BlockFace::West, BlockFace::East, BlockFace::North, BlockFace::South]),
);
pub const CORAL_FAN_AXIS: Orientation = Orientation::Indexed(CowArc::Static("coral_fan_direction"), CowArc::Static(&[BlockFace::North, BlockFace::East]));
pub const RAIL_AXIS: Orientation = Orientation::Indexed(CowArc::Static("rail_direction"), CowArc::Static(&[BlockFace::North, BlockFace::East]));
