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
