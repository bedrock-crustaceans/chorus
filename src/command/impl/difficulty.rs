use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::{Difficulty, WorldState};
use crate::values;
use crate::world::announce::{broadcast, difficulty_changed};
use chorus_core::permission::PermissionLevel;

const DIFFICULTIES: CommandEnum = CommandEnum::new("Difficulty", values!["peaceful", "easy", "normal", "hard", "p", "e", "n", "h"]);

pub const DIFFICULTY_COMMAND: CommandDefinition = CommandDefinition::new("difficulty", "Sets the difficulty level", |context, args| {
    let argument = args.string("difficulty").map(str::to_owned).or_else(|| args.int("difficultyId").map(|id| id.to_string())).unwrap_or_default();
    let difficulty = Difficulty::from_alias(&argument).ok_or_else(|| format!("\"{argument}\" is not a valid difficulty."))?;

    context.world_mut().resource_mut::<WorldState>().difficulty = difficulty;
    broadcast(context.world_mut(), difficulty_changed(difficulty));
    context.reply(format!("Set game difficulty to {}", difficulty.name()));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::enumeration("difficulty", DIFFICULTIES)],
    [CommandParameter::new("difficultyId", ArgumentType::Int)],
]);
