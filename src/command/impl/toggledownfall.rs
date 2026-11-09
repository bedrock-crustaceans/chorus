use crate::command::command_definition::CommandDefinition;
use crate::level::world_state::{WeatherKind, WorldState};
use chorus_core::permission::PermissionLevel;

pub const TOGGLEDOWNFALL_COMMAND: CommandDefinition = CommandDefinition::new("toggledownfall", "Toggles the weather", |context, _args| {
    let mut state = context.world_mut().resource_mut::<WorldState>();
    let (kind, message) = if state.weather.is_raining() { (WeatherKind::Clear, "Toggled downfall off") } else { (WeatherKind::Rain, "Toggled downfall on") };
    state.weather.set(kind, None, &mut rand::rng());
    context.reply(message);
    Ok(())
})
.permission(PermissionLevel::Operator);
