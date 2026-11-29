pub use crate::block::component::redstone_component::{ButtonKind, PlateKind, RedstoneDevice};
use crate::block::state::block_state::BlockState;
use crate::core::math::enums::block_face::BlockFace;
use atomicow::CowArc;
use std::collections::HashMap;

pub const MAX_POWER: u8 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Connection {
    None,
    Side,
    Up,
}

impl Connection {
    pub const fn is_connected(self) -> bool {
        !matches!(self, Connection::None)
    }

    fn from_name(name: &str) -> Option<Connection> {
        match name {
            "none" => Some(Connection::None),
            "side" => Some(Connection::Side),
            "up" => Some(Connection::Up),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wire {
    pub power: u8,
    pub connections: [Connection; 4],
}

impl Wire {
    pub const fn unconnected(power: u8) -> Self {
        Self {
            power,
            connections: [Connection::None; 4],
        }
    }

    pub fn connection(&self, facing: BlockFace) -> Connection {
        horizontal_slot(facing).map_or(Connection::None, |slot| self.connections[slot])
    }

    pub fn is_dot(&self) -> bool {
        self.connections.iter().all(|connection| !connection.is_connected())
    }
}

fn horizontal_slot(facing: BlockFace) -> Option<usize> {
    BlockFace::HORIZONTAL.iter().position(|candidate| *candidate == facing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Torch {
    pub lit: bool,
    pub mount: BlockFace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LeverOrientation {
    DownEastWest,
    DownNorthSouth,
    East,
    North,
    South,
    UpEastWest,
    UpNorthSouth,
    West,
}

impl LeverOrientation {
    const ALL: [LeverOrientation; 8] = [
        LeverOrientation::DownEastWest,
        LeverOrientation::DownNorthSouth,
        LeverOrientation::East,
        LeverOrientation::North,
        LeverOrientation::South,
        LeverOrientation::UpEastWest,
        LeverOrientation::UpNorthSouth,
        LeverOrientation::West,
    ];

    fn name(self) -> &'static str {
        match self {
            LeverOrientation::DownEastWest => "down_east_west",
            LeverOrientation::DownNorthSouth => "down_north_south",
            LeverOrientation::East => "east",
            LeverOrientation::North => "north",
            LeverOrientation::South => "south",
            LeverOrientation::UpEastWest => "up_east_west",
            LeverOrientation::UpNorthSouth => "up_north_south",
            LeverOrientation::West => "west",
        }
    }

    fn from_name(name: &str) -> Option<LeverOrientation> {
        Self::ALL.into_iter().find(|orientation| orientation.name() == name)
    }

    pub const fn mount(self) -> BlockFace {
        match self {
            LeverOrientation::DownEastWest | LeverOrientation::DownNorthSouth => BlockFace::Up,
            LeverOrientation::UpEastWest | LeverOrientation::UpNorthSouth => BlockFace::Down,
            LeverOrientation::East => BlockFace::West,
            LeverOrientation::West => BlockFace::East,
            LeverOrientation::North => BlockFace::South,
            LeverOrientation::South => BlockFace::North,
        }
    }

    pub fn placed_against(face: BlockFace, player: BlockFace) -> LeverOrientation {
        let along_east_west = matches!(player, BlockFace::East | BlockFace::West);
        match face {
            BlockFace::Up if along_east_west => LeverOrientation::UpEastWest,
            BlockFace::Up => LeverOrientation::UpNorthSouth,
            BlockFace::Down if along_east_west => LeverOrientation::DownEastWest,
            BlockFace::Down => LeverOrientation::DownNorthSouth,
            BlockFace::North => LeverOrientation::North,
            BlockFace::South => LeverOrientation::South,
            BlockFace::West => LeverOrientation::West,
            BlockFace::East => LeverOrientation::East,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lever {
    pub orientation: LeverOrientation,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Button {
    pub kind: ButtonKind,
    pub facing: BlockFace,
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Plate {
    pub kind: PlateKind,
    pub power: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Repeater {
    pub input: BlockFace,
    pub delay: u8,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Comparator {
    pub input: BlockFace,
    pub subtract: bool,
    pub lit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Observer {
    pub facing: BlockFace,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DaylightDetector {
    pub inverted: bool,
    pub power: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Door {
    pub block: i32,
    pub upper: bool,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Trapdoor {
    pub block: i32,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Gate {
    pub block: i32,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bulb {
    pub block: i32,
    pub lit: bool,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piston {
    pub facing: BlockFace,
    pub sticky: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PistonArm {
    pub facing: BlockFace,
    pub sticky: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tripwire {
    pub block: i32,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hook {
    pub block: i32,
    pub facing: BlockFace,
    pub attached: bool,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rail {
    pub block: i32,
    pub activator: bool,
    pub direction: u8,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bell {
    pub block: i32,
    pub powered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hopper {
    pub facing: BlockFace,
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Launcher {
    pub facing: BlockFace,
    pub triggered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Component {
    Wire(Wire),
    Block,
    Torch(Torch),
    Lamp { lit: bool },
    Lever(Lever),
    Button(Button),
    Plate(Plate),
    Repeater(Repeater),
    Comparator(Comparator),
    Observer(Observer),
    Daylight(DaylightDetector),
    Door(Door),
    Trapdoor(Trapdoor),
    Gate(Gate),
    Bulb(Bulb),
    Piston(Piston),
    PistonArm(PistonArm),
    NoteBlock,
    Hopper(Hopper),
    Dropper(Launcher),
    Dispenser(Launcher),
    Bell(Bell),
    Rail(Rail),
    Tripwire(Tripwire),
    Hook(Hook),
    Jukebox,
    Tnt,
    Moving,
}

pub type States = HashMap<CowArc<'static, str>, BlockState>;

fn flag(states: &States, name: &str) -> Option<bool> {
    match states.get(name)? {
        BlockState::Bool(value) => Some(*value),
        BlockState::Int(value) => Some(*value != 0),
        BlockState::Enum(_) => None,
    }
}

fn number(states: &States, name: &str) -> Option<i32> {
    match states.get(name)? {
        BlockState::Int(value) => Some(*value),
        BlockState::Bool(value) => Some(*value as i32),
        BlockState::Enum(_) => None,
    }
}

fn text<'a>(states: &'a States, name: &str) -> Option<&'a str> {
    match states.get(name)? {
        BlockState::Enum(value) => Some(value.as_ref()),
        _ => None,
    }
}

fn cardinal(states: &States) -> Option<BlockFace> {
    match text(states, "minecraft:cardinal_direction")? {
        "south" => Some(BlockFace::South),
        "west" => Some(BlockFace::West),
        "north" => Some(BlockFace::North),
        "east" => Some(BlockFace::East),
        _ => None,
    }
}

fn torch_mount(name: &str) -> Option<BlockFace> {
    match name {
        "top" => Some(BlockFace::Down),
        "unknown" => Some(BlockFace::Down),
        other => BlockFace::from_name(other),
    }
}

pub(crate) fn is_unplaced_torch(states: &States) -> bool {
    text(states, "torch_facing_direction") == Some("unknown")
}

fn piston_arm_direction(state: i32) -> Option<BlockFace> {
    let face = BlockFace::from_index(usize::try_from(state).ok()?).ok()?;
    Some(if face.is_horizontal() { face.get_opposite() } else { face })
}

impl Component {
    pub fn decode(block: i32, device: RedstoneDevice, states: &States) -> Option<Component> {
        Some(match device {
            RedstoneDevice::Wire => {
                let mut connections = [Connection::None; 4];
                for (slot, facing) in BlockFace::HORIZONTAL.into_iter().enumerate() {
                    connections[slot] = Connection::from_name(text(states, &format!("redstone_{}", facing.as_str()))?)?;
                }
                Component::Wire(Wire {
                    power: number(states, "redstone_signal")? as u8,
                    connections,
                })
            }
            RedstoneDevice::Block => Component::Block,
            RedstoneDevice::NoteBlock => Component::NoteBlock,
            RedstoneDevice::Torch { lit } => Component::Torch(Torch {
                lit,
                mount: torch_mount(text(states, "torch_facing_direction")?)?,
            }),
            RedstoneDevice::Lamp { lit } => Component::Lamp { lit },
            RedstoneDevice::Lever => Component::Lever(Lever {
                orientation: LeverOrientation::from_name(text(states, "lever_direction")?)?,
                on: flag(states, "open_bit")?,
            }),
            RedstoneDevice::Repeater { powered } => Component::Repeater(Repeater {
                input: cardinal(states)?,
                delay: number(states, "repeater_delay")? as u8,
                powered,
            }),
            RedstoneDevice::Comparator { powered } => {
                if flag(states, "output_lit_bit")? != powered {
                    return None;
                }
                Component::Comparator(Comparator {
                    input: cardinal(states)?,
                    subtract: flag(states, "output_subtract_bit")?,
                    lit: powered,
                })
            }
            RedstoneDevice::Observer => Component::Observer(Observer {
                facing: BlockFace::from_name(text(states, "minecraft:facing_direction")?)?,
                powered: flag(states, "powered_bit")?,
            }),
            RedstoneDevice::DaylightDetector { inverted } => Component::Daylight(DaylightDetector {
                inverted,
                power: number(states, "redstone_signal")? as u8,
            }),
            RedstoneDevice::Piston { sticky } => Component::Piston(Piston {
                facing: piston_arm_direction(number(states, "facing_direction")?)?,
                sticky,
            }),
            RedstoneDevice::PistonArm { sticky } => Component::PistonArm(PistonArm {
                facing: piston_arm_direction(number(states, "facing_direction")?)?,
                sticky,
            }),
            RedstoneDevice::Hopper => Component::Hopper(Hopper {
                facing: BlockFace::from_index(number(states, "facing_direction")? as usize).ok()?,
                locked: flag(states, "toggle_bit")?,
            }),
            RedstoneDevice::Dropper => Component::Dropper(Launcher {
                facing: BlockFace::from_index(number(states, "facing_direction")? as usize).ok()?,
                triggered: flag(states, "triggered_bit")?,
            }),
            RedstoneDevice::Dispenser => Component::Dispenser(Launcher {
                facing: BlockFace::from_index(number(states, "facing_direction")? as usize).ok()?,
                triggered: flag(states, "triggered_bit")?,
            }),
            RedstoneDevice::PoweredRail { activator } => Component::Rail(Rail {
                block,
                activator,
                direction: number(states, "rail_direction")? as u8,
                powered: flag(states, "rail_data_bit")?,
            }),
            RedstoneDevice::Tripwire => Component::Tripwire(Tripwire {
                block,
                powered: flag(states, "powered_bit")?,
            }),
            RedstoneDevice::TripwireHook => Component::Hook(Hook {
                block,
                facing: BlockFace::from_horizontal_index(number(states, "direction")? as usize).ok()?,
                attached: flag(states, "attached_bit")?,
                powered: flag(states, "powered_bit")?,
            }),
            RedstoneDevice::Jukebox => Component::Jukebox,
            RedstoneDevice::Tnt => Component::Tnt,
            RedstoneDevice::MovingBlock => Component::Moving,
            RedstoneDevice::Bell => Component::Bell(Bell {
                block,
                powered: flag(states, "toggle_bit")?,
            }),
            RedstoneDevice::Door => Component::Door(Door {
                block,
                upper: flag(states, "upper_block_bit")?,
                open: flag(states, "open_bit")?,
            }),
            RedstoneDevice::Trapdoor => Component::Trapdoor(Trapdoor {
                block,
                open: flag(states, "open_bit")?,
            }),
            RedstoneDevice::FenceGate => Component::Gate(Gate {
                block,
                open: flag(states, "open_bit")?,
            }),
            RedstoneDevice::CopperBulb => Component::Bulb(Bulb {
                block,
                lit: flag(states, "lit")?,
                powered: flag(states, "powered_bit")?,
            }),
            RedstoneDevice::Button(kind) => Component::Button(Button {
                kind,
                facing: BlockFace::from_index(number(states, "facing_direction")? as usize).ok()?,
                pressed: flag(states, "button_pressed_bit")?,
            }),
            RedstoneDevice::Plate(kind) => Component::Plate(Plate {
                kind,
                power: number(states, "redstone_signal")? as u8,
            }),
        })
    }
}
