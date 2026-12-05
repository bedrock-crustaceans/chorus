use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::{TICKS_PER_DAY, WorldState};
use crate::values;
use chorus_core::permission::PermissionLevel;

const TIME_SPECS: CommandEnum = CommandEnum::new("TimeSpec", values!["day", "night", "noon", "midnight", "sunrise", "sunset"]);
const TIME_QUERIES: CommandEnum = CommandEnum::new("TimeQuery", values!["daytime", "gametime", "day"]);

fn named_time(name: &str) -> Option<i64> {
    match name {
        "day" => Some(1000),
        "noon" => Some(6000),
        "sunset" => Some(12000),
        "night" => Some(13000),
        "midnight" => Some(18000),
        "sunrise" => Some(23000),
        _ => None,
    }
}

pub const TIME_COMMAND: CommandDefinition = CommandDefinition::new("time", "Changes or queries the world's game time", |context, args| {
    let mut state = context.world_mut().resource_mut::<WorldState>();
    let message = match args.overload() {
        0 => {
            let time = args.string("time").and_then(named_time).ok_or("Unknown time.")?;
            state.set_time(time);
            format!("Set the time to {time}")
        }
        1 => {
            let amount = args.int("amount").ok_or("A time is required.")?;
            if amount < 0 {
                return Err("The time cannot be negative.".to_owned());
            }
            state.set_time(amount as i64);
            format!("Set the time to {amount}")
        }
        2 => {
            let amount = args.int("amount").ok_or("An amount is required.")?;
            let time = state.time + amount as i64;
            state.set_time(time);
            format!("Added {amount} to the time")
        }
        _ => match args.string("queryType") {
            Some("daytime") => format!("The time is {}", state.time),
            Some("gametime") => format!("The game time is {}", state.world_ticks),
            Some("day") => format!("The day is {}", state.world_ticks / TICKS_PER_DAY),
            _ => return Err("Unknown query.".to_owned()),
        },
    };
    context.reply(message);
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::literal("set"), CommandParameter::enumeration("time", TIME_SPECS)],
    [CommandParameter::literal("set"), CommandParameter::new("amount", ArgumentType::Int)],
    [CommandParameter::literal("add"), CommandParameter::new("amount", ArgumentType::Int)],
    [CommandParameter::literal("query"), CommandParameter::enumeration("queryType", TIME_QUERIES)],
]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_time_has_a_tick() {
        let specs = TIME_SPECS;
        for name in specs.values.iter() {
            assert!(named_time(name).is_some_and(|time| (0..TICKS_PER_DAY).contains(&time)), "{name}");
        }
    }
}
