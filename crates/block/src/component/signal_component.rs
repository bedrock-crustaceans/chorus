use crate::component::block_component::BlockComponent;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Faces {
    pub absolute: u8,
    pub relative: u8,
}

impl Faces {
    pub const FRONT: u8 = 1;
    pub const BACK: u8 = 2;
    pub const SIDES: u8 = 4;

    pub const NONE: Faces = Faces { absolute: 0, relative: 0 };
    pub const ALL: Faces = Faces { absolute: 0x3F, relative: 0 };
    pub const FACING: Faces = Faces::relative(Self::FRONT);
    pub const OPPOSITE: Faces = Faces::relative(Self::BACK);
    pub const AXIS: Faces = Faces::relative(Self::FRONT | Self::BACK);
    pub const ALL_BUT_FACING: Faces = Faces::relative(Self::BACK | Self::SIDES);

    pub const fn relative(relative: u8) -> Faces {
        Faces { absolute: 0, relative }
    }

    pub const fn only(face: BlockFace) -> Faces {
        Faces {
            absolute: face_bit(face),
            relative: 0,
        }
    }

    pub fn mask(self, facing: Option<BlockFace>) -> u8 {
        let mut mask = self.absolute;
        if let Some(facing) = facing {
            if self.relative & Self::FRONT != 0 {
                mask |= face_bit(facing);
            }
            if self.relative & Self::BACK != 0 {
                mask |= face_bit(facing.get_opposite());
            }
            if self.relative & Self::SIDES != 0 {
                mask |= 0x3F & !face_bit(facing) & !face_bit(facing.get_opposite());
            }
        }
        mask
    }

    pub const fn is_relative(self) -> bool {
        self.relative != 0
    }
}

pub const fn face_bit(face: BlockFace) -> u8 {
    1 << match face {
        BlockFace::Down => 0,
        BlockFace::Up => 1,
        BlockFace::North => 2,
        BlockFace::South => 3,
        BlockFace::West => 4,
        BlockFace::East => 5,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Indexed(&'static str, &'static [BlockFace]),
    Named(&'static str, &'static [(&'static str, BlockFace)]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    Always,
    Never,
    Flag(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    None,
    Constant(u8),
    Level(&'static str),
    Stored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Device,
    Wire(WireStates),
    Piston { sticky: bool, arm: &'static str },
    PistonArm { sticky: bool },
    Moving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireStates {
    pub power: &'static str,
    pub connections: [&'static str; 4],
    pub values: [&'static str; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    ClickedFace,
    ClickedSide,
    Mount,
    StandingMount,
    AwayFromClickedSide,
    PlayerBehind,
    TowardPlayer,
    LookDirection,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactArea {
    pub inset: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SignalComponent {
    pub role: Role,
    pub orientation: Option<Orientation>,
    pub requires: Option<(&'static str, bool)>,
    pub active: Active,
    pub twin: Option<&'static str>,
    pub output: Output,
    pub weak: Faces,
    pub strong: Faces,
    pub wire_connects: Faces,
    pub support: Faces,
    pub notifies: bool,
    pub diode: bool,
    pub observes: bool,
    pub contact: Option<ContactArea>,
    pub placement: Option<Placement>,
    pub reaction: Option<&'static str>,
    pub analog: Option<&'static str>,
}

impl SignalComponent {
    pub const DEVICE: SignalComponent = SignalComponent {
        role: Role::Device,
        orientation: None,
        requires: None,
        active: Active::Always,
        twin: None,
        output: Output::None,
        weak: Faces::NONE,
        strong: Faces::NONE,
        wire_connects: Faces::NONE,
        support: Faces::NONE,
        notifies: false,
        diode: false,
        observes: false,
        contact: None,
        placement: None,
        reaction: None,
        analog: None,
    };
}

impl BlockComponent for SignalComponent {}
