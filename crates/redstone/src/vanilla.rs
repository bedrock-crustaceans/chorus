use super::devices;
use super::diode;
use super::hopper;
use super::launcher;
use super::notes;
use super::power::Grid;
use super::rails;
use super::reaction::{AnalogOutputPlugin, SignalChangedPlugin, SignalObservedPlugin, SignalScheduledPlugin, SignalTouchedPlugin, SignalUsedPlugin};
use super::tripwire;
use crate::block::component::bell_component::BellComponent;
use crate::block::component::button_component::ButtonComponent;
use crate::block::component::comparator_component::ComparatorComponent;
use crate::block::component::copper_bulb_component::CopperBulbComponent;
use crate::block::component::daylight_detector_component::DaylightDetectorComponent;
use crate::block::component::dispenser_component::DispenserComponent;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::hopper_component::HopperComponent;
use crate::block::component::lamp_component::LampComponent;
use crate::block::component::lever_component::LeverComponent;
use crate::block::component::note_block_component::NoteBlockComponent;
use crate::block::component::observer_component::ObserverComponent;
use crate::block::component::openable_component::OpenableComponent;
use crate::block::component::powered_rail_component::PoweredRailComponent;
use crate::block::component::pressure_plate_component::PressurePlateComponent;
use crate::block::component::record_player_component::RecordPlayerComponent;
use crate::block::component::repeater_component::RepeaterComponent;
use crate::block::component::torch_component::TorchComponent;
use crate::block::component::tripwire_component::TripwireComponent;
use crate::block::component::tripwire_hook_component::TripwireHookComponent;
use bevy_app::{App, Plugin};
use glam::IVec3;

fn record_signal(grid: &Grid, position: IVec3, _: &RecordPlayerComponent) -> u8 {
    let record = match grid.level.get_block_entity(grid.dimension, position.into()) {
        Some(nbtx::Value::Compound(tag)) => crate::world::jukebox::record_in(tag),
        _ => None,
    };
    record.and_then(|name| grid.registries.items.record_signal(name)).unwrap_or(0)
}

pub struct VanillaSignalPlugin;

impl Plugin for VanillaSignalPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            AnalogOutputPlugin::<RecordPlayerComponent>::new(record_signal),
            SignalChangedPlugin::<LampComponent>::new(devices::lamp_changed),
            SignalScheduledPlugin::<LampComponent>::new(devices::lamp_scheduled),
            SignalChangedPlugin::<RepeaterComponent>::new(diode::repeater_changed),
            SignalScheduledPlugin::<RepeaterComponent>::new(diode::repeater_scheduled),
            SignalUsedPlugin::<RepeaterComponent>::new(diode::repeater_used),
            SignalChangedPlugin::<ComparatorComponent>::new(diode::comparator_changed),
            SignalScheduledPlugin::<ComparatorComponent>::new(diode::comparator_scheduled),
            SignalUsedPlugin::<ComparatorComponent>::new(diode::comparator_used),
            SignalChangedPlugin::<TorchComponent>::new(devices::torch_changed),
            SignalScheduledPlugin::<TorchComponent>::new(devices::torch_scheduled),
            SignalObservedPlugin::<ObserverComponent>::new(devices::observer_observed),
            SignalScheduledPlugin::<ObserverComponent>::new(devices::observer_scheduled),
        ))
        .add_plugins((
            SignalUsedPlugin::<LeverComponent>::new(devices::lever_used),
            SignalUsedPlugin::<ButtonComponent>::new(devices::button_used),
            SignalScheduledPlugin::<ButtonComponent>::new(devices::button_scheduled),
            SignalTouchedPlugin::<PressurePlateComponent>::new(devices::plate_touched),
            SignalScheduledPlugin::<PressurePlateComponent>::new(devices::plate_scheduled),
            SignalChangedPlugin::<DaylightDetectorComponent>::new(devices::daylight_changed),
            SignalScheduledPlugin::<DaylightDetectorComponent>::new(devices::daylight_scheduled),
            SignalUsedPlugin::<DaylightDetectorComponent>::new(devices::daylight_used),
            SignalTouchedPlugin::<TripwireComponent>::new(tripwire::tripwire_touched),
            SignalScheduledPlugin::<TripwireComponent>::new(tripwire::tripwire_scheduled),
            SignalChangedPlugin::<TripwireHookComponent>::new(tripwire::hook_changed),
            SignalScheduledPlugin::<TripwireHookComponent>::new(tripwire::hook_scheduled),
        ))
        .add_plugins((
            SignalChangedPlugin::<OpenableComponent>::new(devices::openable_changed),
            SignalUsedPlugin::<OpenableComponent>::new(devices::openable_used),
            SignalChangedPlugin::<CopperBulbComponent>::new(devices::copper_bulb_changed),
            SignalChangedPlugin::<BellComponent>::new(devices::bell_changed),
            SignalChangedPlugin::<ExplosiveComponent>::new(devices::explosive_changed),
            SignalChangedPlugin::<NoteBlockComponent>::new(notes::note_block_changed),
            SignalUsedPlugin::<NoteBlockComponent>::new(notes::note_block_used),
            SignalChangedPlugin::<PoweredRailComponent>::new(rails::powered_rail_changed),
            SignalChangedPlugin::<HopperComponent>::new(hopper::hopper_changed),
            SignalScheduledPlugin::<HopperComponent>::new(hopper::hopper_scheduled),
            SignalChangedPlugin::<DispenserComponent>::new(launcher::dispenser_changed),
            SignalScheduledPlugin::<DispenserComponent>::new(launcher::dispenser_scheduled),
        ));
    }
}
