use crate::block_id;
use crate::orientation::{CARDINAL, DIRECTION, FACING_DIRECTION, LEVER_MOUNT, LOOK_DIRECTION, PISTON_FACING, TORCH_MOUNT};
use atomicow::CowArc;
use chorus_block::component::signal_component::{Active, ContactArea, Faces, Output, Role, SignalComponent, WireStates};
use chorus_core::math::enums::block_face::BlockFace;

pub mod sound {
    use atomicow::CowArc;

    pub const CLICK_ON: CowArc<'static, str> = CowArc::Static("button.click_on");
    pub const CLICK_OFF: CowArc<'static, str> = CowArc::Static("button.click_off");
    pub const PLATE_ON: CowArc<'static, str> = CowArc::Static("pressure_plate.click_on");
    pub const PLATE_OFF: CowArc<'static, str> = CowArc::Static("pressure_plate.click_off");
    pub const DOOR_OPEN: CowArc<'static, str> = CowArc::Static("door.open");
    pub const DOOR_CLOSE: CowArc<'static, str> = CowArc::Static("door.close");
    pub const TRAPDOOR_OPEN: CowArc<'static, str> = CowArc::Static("trapdoor.open");
    pub const TRAPDOOR_CLOSE: CowArc<'static, str> = CowArc::Static("trapdoor.close");
    pub const FENCE_GATE_OPEN: CowArc<'static, str> = CowArc::Static("fence_gate.open");
    pub const FENCE_GATE_CLOSE: CowArc<'static, str> = CowArc::Static("fence_gate.close");
    pub const BULB_ON: CowArc<'static, str> = CowArc::Static("copper_bulb.turn_on");
    pub const BULB_OFF: CowArc<'static, str> = CowArc::Static("copper_bulb.turn_off");
    pub const BELL: CowArc<'static, str> = CowArc::Static("bell.hit");
}

pub mod reaction {
    use super::sound;
    use atomicow::CowArc;
    use chorus_block::component::bell_component::BellComponent;
    use chorus_block::component::button_component::ButtonComponent;
    use chorus_block::component::comparator_component::ComparatorComponent;
    use chorus_block::component::copper_bulb_component::CopperBulbComponent;
    use chorus_block::component::daylight_detector_component::DaylightDetectorComponent;
    use chorus_block::component::dispenser_component::DispenserComponent;
    use chorus_block::component::hopper_component::HopperComponent;
    use chorus_block::component::lamp_component::LampComponent;
    use chorus_block::component::lever_component::LeverComponent;
    use chorus_block::component::openable_component::OpenableComponent;
    use chorus_block::component::powered_rail_component::PoweredRailComponent;
    use chorus_block::component::pressure_plate_component::{PressurePlateComponent, Weighting};
    use chorus_block::component::repeater_component::RepeaterComponent;
    use chorus_block::component::torch_component::TorchComponent;
    use chorus_block::component::tripwire_component::TripwireComponent;
    use chorus_block::component::tripwire_hook_component::TripwireHookComponent;

    const OPEN: CowArc<'static, str> = CowArc::Static("open_bit");
    const POWERED: CowArc<'static, str> = CowArc::Static("powered_bit");
    const TOGGLE: CowArc<'static, str> = CowArc::Static("toggle_bit");
    const SIGNAL: CowArc<'static, str> = CowArc::Static("redstone_signal");
    const WIRE_REACH: i32 = 41;
    const LAUNCH_DELAY: i64 = 4;

    pub const LAMP: LampComponent = LampComponent { off_delay: 4 };
    pub const REPEATER: RepeaterComponent = RepeaterComponent {
        delay: CowArc::Static("repeater_delay"),
        delays: 4,
    };
    pub const COMPARATOR: ComparatorComponent = ComparatorComponent {
        subtract: CowArc::Static("output_subtract_bit"),
    };
    pub const TORCH: TorchComponent = TorchComponent { burnout: 8, window: 60, relight: 160 };
    pub const LEVER: LeverComponent = LeverComponent {
        sounds: [sound::CLICK_ON, sound::CLICK_OFF],
    };
    pub const STONE_BUTTON: ButtonComponent = ButtonComponent {
        duration: 20,
        sounds: [sound::CLICK_ON, sound::CLICK_OFF],
    };
    pub const WOODEN_BUTTON: ButtonComponent = ButtonComponent { duration: 30, ..STONE_BUTTON };
    pub const STONE_PRESSURE_PLATE: PressurePlateComponent = PressurePlateComponent {
        level: SIGNAL,
        weighting: Weighting::Living,
        recheck: 20,
        sounds: [sound::PLATE_ON, sound::PLATE_OFF],
    };
    pub const WOODEN_PRESSURE_PLATE: PressurePlateComponent = PressurePlateComponent {
        weighting: Weighting::Any,
        ..STONE_PRESSURE_PLATE
    };
    pub const LIGHT_PRESSURE_PLATE: PressurePlateComponent = PressurePlateComponent {
        weighting: Weighting::Count,
        ..STONE_PRESSURE_PLATE
    };
    pub const HEAVY_PRESSURE_PLATE: PressurePlateComponent = PressurePlateComponent {
        weighting: Weighting::Tens,
        ..STONE_PRESSURE_PLATE
    };
    pub const DAYLIGHT_DETECTOR: DaylightDetectorComponent = DaylightDetectorComponent {
        inverted: false,
        level: SIGNAL,
        interval: 20,
    };
    pub const INVERTED_DAYLIGHT_DETECTOR: DaylightDetectorComponent = DaylightDetectorComponent { inverted: true, ..DAYLIGHT_DETECTOR };
    pub const TRIPWIRE: TripwireComponent = TripwireComponent {
        powered: POWERED,
        reach: WIRE_REACH,
        recheck: 10,
    };
    pub const TRIPWIRE_HOOK: TripwireHookComponent = TripwireHookComponent {
        attached: CowArc::Static("attached_bit"),
        powered: POWERED,
        reach: WIRE_REACH,
    };
    pub const DOOR: OpenableComponent = OpenableComponent {
        open: OPEN,
        halves: Some(CowArc::Static("upper_block_bit")),
        sounds: [sound::DOOR_OPEN, sound::DOOR_CLOSE],
    };
    pub const TRAPDOOR: OpenableComponent = OpenableComponent {
        open: OPEN,
        halves: None,
        sounds: [sound::TRAPDOOR_OPEN, sound::TRAPDOOR_CLOSE],
    };
    pub const FENCE_GATE: OpenableComponent = OpenableComponent {
        open: OPEN,
        halves: None,
        sounds: [sound::FENCE_GATE_OPEN, sound::FENCE_GATE_CLOSE],
    };
    pub const COPPER_BULB: CopperBulbComponent = CopperBulbComponent {
        lit: CowArc::Static("lit"),
        powered: POWERED,
        sounds: [sound::BULB_ON, sound::BULB_OFF],
    };
    pub const BELL: BellComponent = BellComponent { state: TOGGLE, sound: sound::BELL };
    pub const POWERED_RAIL: PoweredRailComponent = PoweredRailComponent {
        powered: CowArc::Static("rail_data_bit"),
        direction: CowArc::Static("rail_direction"),
        reach: 8,
    };
    pub const HOPPER: HopperComponent = HopperComponent { locked: TOGGLE, cooldown: 4 };
    pub const DROPPER: DispenserComponent = DispenserComponent {
        triggered: CowArc::Static("triggered_bit"),
        delay: LAUNCH_DELAY,
        dropper: true,
    };
    pub const DISPENSER: DispenserComponent = DispenserComponent { dropper: false, ..DROPPER };
}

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
    ..SignalComponent::DEVICE
};

pub const BUTTON: SignalComponent = SignalComponent {
    orientation: Some(FACING_DIRECTION),
    active: Active::Flag(CowArc::Static("button_pressed_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::ALL,
    notifies: true,
    ..SignalComponent::DEVICE
};

pub const PRESSURE_PLATE: SignalComponent = SignalComponent {
    output: Output::Level(CowArc::Static("redstone_signal")),
    weak: Faces::ALL,
    strong: FLOOR,
    wire_connects: Faces::ALL,
    notifies: true,
    contact: Some(ContactArea { inset: 0.125, height: 0.25 }),
    ..SignalComponent::DEVICE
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
    ..SignalComponent::DEVICE
};

pub const DAYLIGHT_DETECTOR: SignalComponent = SignalComponent {
    twin: Some(CowArc::Static(block_id::DAYLIGHT_DETECTOR_INVERTED)),
    output: Output::Level(CowArc::Static("redstone_signal")),
    weak: Faces::ALL,
    wire_connects: Faces::ALL,
    notifies: true,
    ..SignalComponent::DEVICE
};

pub const INVERTED_DAYLIGHT_DETECTOR: SignalComponent = SignalComponent {
    twin: Some(CowArc::Static(block_id::DAYLIGHT_DETECTOR)),
    ..DAYLIGHT_DETECTOR
};

pub const PISTON: SignalComponent = SignalComponent {
    role: Role::Piston {
        sticky: false,
        arm: CowArc::Static(block_id::PISTON_ARM_COLLISION),
    },
    orientation: Some(PISTON_FACING),
    wire_connects: Faces::ALL_BUT_FACING,
    notifies: true,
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

pub const FACING_DEVICE: SignalComponent = SignalComponent {
    orientation: Some(FACING_DIRECTION),
    ..SignalComponent::DEVICE
};

pub const WIRE_CONNECTED: SignalComponent = SignalComponent {
    wire_connects: Faces::ALL,
    ..SignalComponent::DEVICE
};

pub const SOURCE: SignalComponent = SignalComponent {
    source: true,
    ..SignalComponent::DEVICE
};

pub const CONNECTING_SOURCE: SignalComponent = SignalComponent { wire_connects: Faces::ALL, ..SOURCE };

pub const EMITTING_SOURCE: SignalComponent = SignalComponent {
    output: Output::Emitted,
    weak: Faces::ALL,
    ..CONNECTING_SOURCE
};

pub const LECTERN: SignalComponent = SignalComponent {
    active: Active::Flag(CowArc::Static("powered_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::only(BlockFace::Down),
    notifies: true,
    ..CONNECTING_SOURCE
};

pub const TRAPPED_CHEST: SignalComponent = SignalComponent {
    output: Output::Emitted,
    weak: Faces::ALL,
    strong: Faces::only(BlockFace::Down),
    ..SOURCE
};

pub const RAIL: SignalComponent = SignalComponent {
    notifies: true,
    ..SignalComponent::DEVICE
};

pub const TRIPWIRE: SignalComponent = SignalComponent {
    contact: Some(ContactArea { inset: 0.0, height: 0.15625 }),
    ..SignalComponent::DEVICE
};

pub const TRIPWIRE_HOOK: SignalComponent = SignalComponent {
    orientation: Some(DIRECTION),
    active: Active::Flag(CowArc::Static("powered_bit")),
    output: FULL,
    weak: Faces::ALL,
    strong: Faces::OPPOSITE,
    wire_connects: Faces::ALL,
    notifies: true,
    ..SignalComponent::DEVICE
};
