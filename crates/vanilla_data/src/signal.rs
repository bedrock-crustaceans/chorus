use crate::block_id;
use atomicow::CowArc;
use chorus_block::component::signal_component::{Active, ContactArea, Faces, Output, Placement, Role, SignalComponent, WireStates};
use chorus_block::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

pub mod reaction {
    pub const TORCH: &str = "minecraft:redstone_torch";
    pub const LAMP: &str = "minecraft:redstone_lamp";
    pub const LEVER: &str = "minecraft:lever";
    pub const STONE_BUTTON: &str = "minecraft:stone_button";
    pub const WOODEN_BUTTON: &str = "minecraft:wooden_button";
    pub const STONE_PRESSURE_PLATE: &str = "minecraft:stone_pressure_plate";
    pub const WOODEN_PRESSURE_PLATE: &str = "minecraft:wooden_pressure_plate";
    pub const LIGHT_PRESSURE_PLATE: &str = "minecraft:light_weighted_pressure_plate";
    pub const HEAVY_PRESSURE_PLATE: &str = "minecraft:heavy_weighted_pressure_plate";
    pub const REPEATER: &str = "minecraft:repeater";
    pub const COMPARATOR: &str = "minecraft:comparator";
    pub const OBSERVER: &str = "minecraft:observer";
    pub const DAYLIGHT_DETECTOR: &str = "minecraft:daylight_detector";
    pub const INVERTED_DAYLIGHT_DETECTOR: &str = "minecraft:daylight_detector_inverted";
    pub const DOOR: &str = "minecraft:door";
    pub const TRAPDOOR: &str = "minecraft:trapdoor";
    pub const FENCE_GATE: &str = "minecraft:fence_gate";
    pub const COPPER_BULB: &str = "minecraft:copper_bulb";
    pub const NOTE_BLOCK: &str = "minecraft:noteblock";
    pub const HOPPER: &str = "minecraft:hopper";
    pub const DROPPER: &str = "minecraft:dropper";
    pub const DISPENSER: &str = "minecraft:dispenser";
    pub const BELL: &str = "minecraft:bell";
    pub const POWERED_RAIL: &str = "minecraft:golden_rail";
    pub const ACTIVATOR_RAIL: &str = "minecraft:activator_rail";
    pub const TRIPWIRE: &str = "minecraft:trip_wire";
    pub const TRIPWIRE_HOOK: &str = "minecraft:tripwire_hook";
    pub const TNT: &str = "minecraft:tnt";
    pub const JUKEBOX: &str = "minecraft:jukebox";
}

const ALL_FACES: &[BlockFace] = &[BlockFace::Down, BlockFace::Up, BlockFace::North, BlockFace::South, BlockFace::West, BlockFace::East];
const HORIZONTAL_FACES: &[BlockFace] = &[BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East];
const PISTON_FACES: &[BlockFace] = &[BlockFace::Down, BlockFace::Up, BlockFace::South, BlockFace::North, BlockFace::East, BlockFace::West];

pub(crate) const FACING_DIRECTION: Orientation = Orientation::Indexed(CowArc::Static("facing_direction"), CowArc::Static(ALL_FACES));
const PISTON_FACING: Orientation = Orientation::Indexed(CowArc::Static("facing_direction"), CowArc::Static(PISTON_FACES));
const CARDINAL: Orientation = Orientation::Named(
    CowArc::Static("minecraft:cardinal_direction"),
    CowArc::Static(&[
        (CowArc::Static("south"), BlockFace::South),
        (CowArc::Static("west"), BlockFace::West),
        (CowArc::Static("north"), BlockFace::North),
        (CowArc::Static("east"), BlockFace::East),
    ]),
);
pub(crate) const TORCH_MOUNT: Orientation = Orientation::Named(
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
pub(crate) const LEVER_MOUNT: Orientation = Orientation::Named(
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
const LOOK_DIRECTION: Orientation = Orientation::Named(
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

const FLOOR: Faces = Faces::only(BlockFace::Down);
const FULL: Output = Output::Constant(15);

pub const WIRE: SignalComponent = SignalComponent {
    role: Role::Wire(WireStates {
        power: CowArc::Static("redstone_signal"),
        connections: [
            CowArc::Static("redstone_north"),
            CowArc::Static("redstone_east"),
            CowArc::Static("redstone_south"),
            CowArc::Static("redstone_west"),
        ],
        values: [CowArc::Static("none"), CowArc::Static("side"), CowArc::Static("up")],
    }),
    wire_connects: Faces::ALL,
    notifies: true,
    ..SignalComponent::DEVICE
};

pub const REDSTONE_BLOCK: SignalComponent = SignalComponent {
    output: FULL,
    weak: Faces::ALL,
    wire_connects: Faces::ALL,
    notifies: true,
    ..SignalComponent::DEVICE
};

pub const TORCH: SignalComponent = SignalComponent {
    orientation: Some(TORCH_MOUNT),
    twin: Some(CowArc::Static(block_id::UNLIT_REDSTONE_TORCH)),
    output: FULL,
    weak: Faces::ALL_BUT_FACING,
    strong: Faces::only(BlockFace::Up),
    wire_connects: Faces::ALL,
    notifies: true,
    placement: Some(Placement::StandingMount),
    reaction: Some(CowArc::Static(reaction::TORCH)),
    ..SignalComponent::DEVICE
};

pub const UNLIT_TORCH: SignalComponent = SignalComponent {
    active: Active::Never,
    twin: Some(CowArc::Static(block_id::REDSTONE_TORCH)),
    ..TORCH
};

pub const LAMP: SignalComponent = SignalComponent {
    active: Active::Never,
    twin: Some(CowArc::Static(block_id::LIT_REDSTONE_LAMP)),
    reaction: Some(CowArc::Static(reaction::LAMP)),
    ..SignalComponent::DEVICE
};

pub const LIT_LAMP: SignalComponent = SignalComponent {
    active: Active::Always,
    twin: Some(CowArc::Static(block_id::REDSTONE_LAMP)),
    ..LAMP
};

pub const LEVER: SignalComponent = SignalComponent {
    orientation: Some(LEVER_MOUNT),
    active: Active::Flag(CowArc::Static("open_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::FACING,
    wire_connects: Faces::ALL,
    notifies: true,
    placement: Some(Placement::Mount),
    reaction: Some(CowArc::Static(reaction::LEVER)),
    ..SignalComponent::DEVICE
};

pub const STONE_BUTTON: SignalComponent = SignalComponent {
    orientation: Some(FACING_DIRECTION),
    active: Active::Flag(CowArc::Static("button_pressed_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::ALL,
    notifies: true,
    placement: Some(Placement::ClickedFace),
    reaction: Some(CowArc::Static(reaction::STONE_BUTTON)),
    ..SignalComponent::DEVICE
};

pub const WOODEN_BUTTON: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::WOODEN_BUTTON)),
    ..STONE_BUTTON
};

pub const STONE_PRESSURE_PLATE: SignalComponent = SignalComponent {
    output: Output::Level(CowArc::Static("redstone_signal")),
    weak: Faces::ALL,
    strong: FLOOR,
    wire_connects: Faces::ALL,
    notifies: true,
    contact: Some(ContactArea { inset: 0.125, height: 0.25 }),
    reaction: Some(CowArc::Static(reaction::STONE_PRESSURE_PLATE)),
    ..SignalComponent::DEVICE
};

pub const WOODEN_PRESSURE_PLATE: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::WOODEN_PRESSURE_PLATE)),
    ..STONE_PRESSURE_PLATE
};

pub const LIGHT_PRESSURE_PLATE: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::LIGHT_PRESSURE_PLATE)),
    ..STONE_PRESSURE_PLATE
};

pub const HEAVY_PRESSURE_PLATE: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::HEAVY_PRESSURE_PLATE)),
    ..STONE_PRESSURE_PLATE
};

pub const REPEATER: SignalComponent = SignalComponent {
    orientation: Some(CARDINAL),
    active: Active::Never,
    twin: Some(CowArc::Static(block_id::POWERED_REPEATER)),
    output: FULL,
    weak: Faces::OPPOSITE,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::AXIS,
    notifies: true,
    diode: true,
    placement: Some(Placement::PlayerBehind),
    reaction: Some(CowArc::Static(reaction::REPEATER)),
    ..SignalComponent::DEVICE
};

pub const POWERED_REPEATER: SignalComponent = SignalComponent {
    active: Active::Always,
    twin: Some(CowArc::Static(block_id::UNPOWERED_REPEATER)),
    ..REPEATER
};

pub const COMPARATOR: SignalComponent = SignalComponent {
    orientation: Some(CARDINAL),
    requires: Some((CowArc::Static("output_lit_bit"), false)),
    active: Active::Never,
    twin: Some(CowArc::Static(block_id::POWERED_COMPARATOR)),
    output: Output::Stored,
    weak: Faces::OPPOSITE,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::ALL,
    notifies: true,
    diode: true,
    placement: Some(Placement::PlayerBehind),
    reaction: Some(CowArc::Static(reaction::COMPARATOR)),
    ..SignalComponent::DEVICE
};

pub const POWERED_COMPARATOR: SignalComponent = SignalComponent {
    requires: Some((CowArc::Static("output_lit_bit"), true)),
    active: Active::Always,
    twin: Some(CowArc::Static(block_id::UNPOWERED_COMPARATOR)),
    ..COMPARATOR
};

pub const OBSERVER: SignalComponent = SignalComponent {
    orientation: Some(LOOK_DIRECTION),
    active: Active::Flag(CowArc::Static("powered_bit")),
    output: FULL,
    weak: Faces::OPPOSITE,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::FACING,
    notifies: true,
    observes: true,
    placement: Some(Placement::LookDirection),
    reaction: Some(CowArc::Static(reaction::OBSERVER)),
    ..SignalComponent::DEVICE
};

pub const DAYLIGHT_DETECTOR: SignalComponent = SignalComponent {
    twin: Some(CowArc::Static(block_id::DAYLIGHT_DETECTOR_INVERTED)),
    output: Output::Level(CowArc::Static("redstone_signal")),
    weak: Faces::ALL,
    wire_connects: Faces::ALL,
    notifies: true,
    reaction: Some(CowArc::Static(reaction::DAYLIGHT_DETECTOR)),
    ..SignalComponent::DEVICE
};

pub const INVERTED_DAYLIGHT_DETECTOR: SignalComponent = SignalComponent {
    twin: Some(CowArc::Static(block_id::DAYLIGHT_DETECTOR)),
    reaction: Some(CowArc::Static(reaction::INVERTED_DAYLIGHT_DETECTOR)),
    ..DAYLIGHT_DETECTOR
};

pub const DOOR: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::DOOR)),
    ..SignalComponent::DEVICE
};

pub const TRAPDOOR: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::TRAPDOOR)),
    ..SignalComponent::DEVICE
};

pub const FENCE_GATE: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::FENCE_GATE)),
    ..SignalComponent::DEVICE
};

pub const COPPER_BULB: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::COPPER_BULB)),
    ..SignalComponent::DEVICE
};

pub const PISTON: SignalComponent = SignalComponent {
    role: Role::Piston {
        sticky: false,
        arm: CowArc::Static(block_id::PISTON_ARM_COLLISION),
    },
    orientation: Some(PISTON_FACING),
    wire_connects: Faces::ALL_BUT_FACING,
    notifies: true,
    placement: Some(Placement::TowardPlayer),
    ..SignalComponent::DEVICE
};

pub const STICKY_PISTON: SignalComponent = SignalComponent {
    role: Role::Piston {
        sticky: true,
        arm: CowArc::Static(block_id::STICKY_PISTON_ARM_COLLISION),
    },
    ..PISTON
};

pub const PISTON_ARM: SignalComponent = SignalComponent {
    role: Role::PistonArm { sticky: false },
    orientation: Some(PISTON_FACING),
    ..SignalComponent::DEVICE
};

pub const STICKY_PISTON_ARM: SignalComponent = SignalComponent {
    role: Role::PistonArm { sticky: true },
    ..PISTON_ARM
};

pub const MOVING_BLOCK: SignalComponent = SignalComponent {
    role: Role::Moving,
    ..SignalComponent::DEVICE
};

pub const NOTE_BLOCK: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::NOTE_BLOCK)),
    ..SignalComponent::DEVICE
};

pub const HOPPER: SignalComponent = SignalComponent {
    orientation: Some(FACING_DIRECTION),
    placement: Some(Placement::AwayFromClickedSide),
    reaction: Some(CowArc::Static(reaction::HOPPER)),
    ..SignalComponent::DEVICE
};

pub const DROPPER: SignalComponent = SignalComponent {
    orientation: Some(FACING_DIRECTION),
    placement: Some(Placement::TowardPlayer),
    reaction: Some(CowArc::Static(reaction::DROPPER)),
    ..SignalComponent::DEVICE
};

pub const DISPENSER: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::DISPENSER)),
    ..DROPPER
};

pub const BELL: SignalComponent = SignalComponent {
    wire_connects: Faces::ALL,
    reaction: Some(CowArc::Static(reaction::BELL)),
    ..SignalComponent::DEVICE
};

pub const POWERED_RAIL: SignalComponent = SignalComponent {
    notifies: true,
    reaction: Some(CowArc::Static(reaction::POWERED_RAIL)),
    ..SignalComponent::DEVICE
};

pub const ACTIVATOR_RAIL: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::ACTIVATOR_RAIL)),
    ..POWERED_RAIL
};

pub const TRIPWIRE: SignalComponent = SignalComponent {
    contact: Some(ContactArea { inset: 0.0, height: 0.15625 }),
    reaction: Some(CowArc::Static(reaction::TRIPWIRE)),
    ..SignalComponent::DEVICE
};

pub const TRIPWIRE_HOOK: SignalComponent = SignalComponent {
    orientation: Some(Orientation::Indexed(CowArc::Static("direction"), CowArc::Static(HORIZONTAL_FACES))),
    active: Active::Flag(CowArc::Static("powered_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::ALL,
    notifies: true,
    placement: Some(Placement::ClickedSide),
    reaction: Some(CowArc::Static(reaction::TRIPWIRE_HOOK)),
    ..SignalComponent::DEVICE
};

pub const JUKEBOX: SignalComponent = SignalComponent {
    wire_connects: Faces::ALL,
    analog: Some(CowArc::Static(reaction::JUKEBOX)),
    ..SignalComponent::DEVICE
};

pub const TNT: SignalComponent = SignalComponent {
    reaction: Some(CowArc::Static(reaction::TNT)),
    ..SignalComponent::DEVICE
};
