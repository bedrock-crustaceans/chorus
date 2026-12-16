use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::{MAX_WEATHER_DURATION, WeatherKind, WorldState};
use crate::values;
use crate::world::weather::WeatherRng;
use bevy_ecs::world::Mut;
use chorus_core::permission::PermissionLevel;

const WEATHER_TYPE: CommandEnum = CommandEnum::new("WeatherType", values!["clear", "rain", "thunder"]);

pub const WEATHER_COMMAND: CommandDefinition = CommandDefinition::new("weather", "Sets the weather", |context, args| {
    let (kind, label) = match args.string("type") {
        Some("clear") => (WeatherKind::Clear, "clear"),
        Some("rain") => (WeatherKind::Rain, "rain"),
        Some("thunder") => (WeatherKind::Thunder, "thunder"),
        _ => return Err("Unknown weather type.".into()),
    };
    let duration = args.int("duration");
    if duration.is_some_and(|ticks| !(1..=MAX_WEATHER_DURATION).contains(&ticks)) {
        return Err(format!("The duration must be between 1 and {MAX_WEATHER_DURATION} ticks.").into());
    }

    let level = context.level();
    context
        .world_mut()
        .resource_scope(|world, mut rng: Mut<WeatherRng>| world.get_mut::<WorldState>(level).expect("a level has a state").weather.set(kind, duration, &mut rng.0));
    context.reply(format!("Changed the weather to {label}"));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::enumeration("type", WEATHER_TYPE), CommandParameter::new("duration", ArgumentType::Int).optional()]]);
