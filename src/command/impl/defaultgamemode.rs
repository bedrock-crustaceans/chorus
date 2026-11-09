use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::WorldState;
use crate::player::gamemode::Gamemode;
use crate::values;
use crate::world::announce::{broadcast, default_gamemode_changed};
use chorus_core::permission::PermissionLevel;

const GAME_MODES: CommandEnum = CommandEnum::new("DefaultGameMode", values!["survival", "creative", "adventure", "spectator", "s", "c", "a"]);

pub const DEFAULTGAMEMODE_COMMAND: CommandDefinition = CommandDefinition::new("defaultgamemode", "Sets the default game mode for new players", |context, args| {
    let argument = args.string("gameMode").map(str::to_owned).or_else(|| args.int("gameModeId").map(|id| id.to_string())).unwrap_or_default();
    let gamemode = Gamemode::from_alias(&argument).ok_or_else(|| format!("\"{argument}\" is not a valid game mode."))?;

    context.world_mut().resource_mut::<WorldState>().default_gamemode = gamemode.id();
    broadcast(context.world_mut(), default_gamemode_changed(gamemode));
    context.reply(format!("The world's default game mode is now {}", gamemode.name()));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::enumeration("gameMode", GAME_MODES)],
    [CommandParameter::new("gameModeId", ArgumentType::Int)],
]);
