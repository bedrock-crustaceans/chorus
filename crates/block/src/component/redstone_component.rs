use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonKind {
    Stone,
    Wood,
}

impl ButtonKind {
    pub const fn press_duration(self) -> i64 {
        match self {
            ButtonKind::Stone => 20,
            ButtonKind::Wood => 30,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlateKind {
    Stone,
    Wood,
    Light,
    Heavy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedstoneDevice {
    Wire,
    Block,
    Torch { lit: bool },
    Lamp { lit: bool },
    Lever,
    Button(ButtonKind),
    Plate(PlateKind),
    Repeater { powered: bool },
    Comparator { powered: bool },
    Observer,
    DaylightDetector { inverted: bool },
    Door,
    Trapdoor,
    FenceGate,
    CopperBulb,
    Piston { sticky: bool },
    PistonArm { sticky: bool },
    NoteBlock,
    Hopper,
    Dropper,
    Dispenser,
    Bell,
    PoweredRail { activator: bool },
    Tripwire,
    TripwireHook,
    Jukebox,
    Tnt,
    MovingBlock,
}

#[derive(Clone, Copy, Debug)]
pub struct RedstoneComponent {
    pub device: RedstoneDevice,
}

impl RedstoneComponent {
    pub const fn new(device: RedstoneDevice) -> Self {
        Self { device }
    }
}

impl BlockComponent for RedstoneComponent {}
