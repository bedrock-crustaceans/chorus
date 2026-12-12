use super::devices::{
    DAYLIGHT_SAMPLE_INTERVAL, DaylightSensor, IgniteWhenPowered, Inverter, LAMP_TURN_OFF_DELAY, LightWhenPowered, OpenWhenPowered, PLATE_RECHECK_INTERVAL, PressurePlate, PulseOnChange, PulseOnUse,
    RingOnRisingEdge, ToggleOnRisingEdge, ToggleOnUse, Weighting,
};
use super::diode::{Comparator, Repeater};
use super::hopper::{HOPPER_INTERVAL, TransferItems};
use super::launcher::{LAUNCH_DELAY, LaunchOnRisingEdge};
use super::notes::NoteBlock;
use super::power::Grid;
use super::rails::{CHAIN_LIMIT, PoweredRail};
use super::reaction::{AnalogOutput, SignalReactions};
use super::sound;
use super::tripwire::{RELEASE_RECHECK, TripwireHook, TripwireString, WIRE_REACH};
use chorus_vanilla_data::signal::reaction;
use glam::IVec3;

const OPEN: &str = "open_bit";
const POWERED: &str = "powered_bit";
const TOGGLE: &str = "toggle_bit";
const SIGNAL: &str = "redstone_signal";

fn plate(weighting: Weighting) -> PressurePlate {
    PressurePlate {
        level: SIGNAL,
        weighting,
        recheck: PLATE_RECHECK_INTERVAL,
        sounds: [sound::PLATE_ON, sound::PLATE_OFF],
    }
}

#[derive(Debug)]
pub struct RecordSignal;

impl AnalogOutput for RecordSignal {
    fn level(&self, grid: &Grid, position: IVec3) -> u8 {
        let record = match grid.level.get_block_entity(grid.dimension, position.into()) {
            Some(nbtx::Value::Compound(tag)) => crate::world::jukebox::record_in(tag),
            _ => None,
        };
        record.and_then(|name| grid.registries.items.record_signal(name)).unwrap_or(0)
    }
}

pub fn reactions() -> SignalReactions {
    let mut reactions = SignalReactions::default();
    reactions.register_analog(reaction::JUKEBOX, RecordSignal);
    reactions
        .register(reaction::LAMP, LightWhenPowered { off_delay: LAMP_TURN_OFF_DELAY })
        .register(reaction::REPEATER, Repeater { delay: "repeater_delay", delays: 4 })
        .register(reaction::COMPARATOR, Comparator { subtract: "output_subtract_bit" })
        .register(reaction::TORCH, Inverter { burnout: 8, window: 60, relight: 160 })
        .register(reaction::OBSERVER, PulseOnChange)
        .register(
            reaction::LEVER,
            ToggleOnUse {
                sounds: [sound::CLICK_ON, sound::CLICK_OFF],
            },
        )
        .register(
            reaction::STONE_BUTTON,
            PulseOnUse {
                duration: 20,
                sounds: [sound::CLICK_ON, sound::CLICK_OFF],
            },
        )
        .register(
            reaction::WOODEN_BUTTON,
            PulseOnUse {
                duration: 30,
                sounds: [sound::CLICK_ON, sound::CLICK_OFF],
            },
        )
        .register(reaction::STONE_PRESSURE_PLATE, plate(Weighting::Living))
        .register(reaction::WOODEN_PRESSURE_PLATE, plate(Weighting::Any))
        .register(reaction::LIGHT_PRESSURE_PLATE, plate(Weighting::Count))
        .register(reaction::HEAVY_PRESSURE_PLATE, plate(Weighting::Tens))
        .register(
            reaction::DAYLIGHT_DETECTOR,
            DaylightSensor {
                inverted: false,
                level: SIGNAL,
                interval: DAYLIGHT_SAMPLE_INTERVAL,
            },
        )
        .register(
            reaction::INVERTED_DAYLIGHT_DETECTOR,
            DaylightSensor {
                inverted: true,
                level: SIGNAL,
                interval: DAYLIGHT_SAMPLE_INTERVAL,
            },
        )
        .register(
            reaction::TRIPWIRE,
            TripwireString {
                powered: POWERED,
                hook: reaction::TRIPWIRE_HOOK,
                reach: WIRE_REACH,
                recheck: RELEASE_RECHECK,
            },
        )
        .register(
            reaction::TRIPWIRE_HOOK,
            TripwireHook {
                attached: "attached_bit",
                powered: POWERED,
                string: reaction::TRIPWIRE,
                reach: WIRE_REACH,
            },
        )
        .register(
            reaction::DOOR,
            OpenWhenPowered {
                open: OPEN,
                halves: Some("upper_block_bit"),
                sounds: [sound::DOOR_OPEN, sound::DOOR_CLOSE],
            },
        )
        .register(
            reaction::TRAPDOOR,
            OpenWhenPowered {
                open: OPEN,
                halves: None,
                sounds: [sound::TRAPDOOR_OPEN, sound::TRAPDOOR_CLOSE],
            },
        )
        .register(
            reaction::FENCE_GATE,
            OpenWhenPowered {
                open: OPEN,
                halves: None,
                sounds: [sound::FENCE_GATE_OPEN, sound::FENCE_GATE_CLOSE],
            },
        )
        .register(
            reaction::COPPER_BULB,
            ToggleOnRisingEdge {
                lit: "lit",
                powered: POWERED,
                sounds: [sound::BULB_ON, sound::BULB_OFF],
            },
        )
        .register(reaction::BELL, RingOnRisingEdge { state: TOGGLE, sound: sound::BELL })
        .register(reaction::TNT, IgniteWhenPowered)
        .register(reaction::NOTE_BLOCK, NoteBlock)
        .register(
            reaction::POWERED_RAIL,
            PoweredRail {
                powered: "rail_data_bit",
                direction: "rail_direction",
                reach: CHAIN_LIMIT,
            },
        )
        .register(
            reaction::ACTIVATOR_RAIL,
            PoweredRail {
                powered: "rail_data_bit",
                direction: "rail_direction",
                reach: CHAIN_LIMIT,
            },
        )
        .register(
            reaction::HOPPER,
            TransferItems {
                locked: TOGGLE,
                interval: HOPPER_INTERVAL,
            },
        )
        .register(
            reaction::DROPPER,
            LaunchOnRisingEdge {
                triggered: "triggered_bit",
                delay: LAUNCH_DELAY,
                dropper: true,
            },
        )
        .register(
            reaction::DISPENSER,
            LaunchOnRisingEdge {
                triggered: "triggered_bit",
                delay: LAUNCH_DELAY,
                dropper: false,
            },
        );
    reactions
}
