use crate::command::command_definition::CommandDefinition;
use crate::level::world_state::{WeatherKind, WorldState};
use crate::world::weather::WeatherRng;
use bevy_ecs::world::Mut;
use chorus_core::permission::PermissionLevel;

pub const TOGGLEDOWNFALL_COMMAND: CommandDefinition = CommandDefinition::new("toggledownfall", "Toggles the weather", |context, _args| {
    let level = context.level();
    let message = context.world_mut().resource_scope(|world, mut rng: Mut<WeatherRng>| {
        let mut state = world.get_mut::<WorldState>(level).expect("a level has a state");
        let (kind, message) = if state.weather.is_raining() { (WeatherKind::Clear, "Toggled downfall off") } else { (WeatherKind::Rain, "Toggled downfall on") };
        state.weather.set(kind, None, &mut rng.0);
        message
    });
    context.reply(message);
    Ok(())
})
.permission(PermissionLevel::Operator);
