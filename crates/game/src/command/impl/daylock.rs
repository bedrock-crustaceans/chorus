use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{CommandEnum, CommandParameter};
use crate::values;
use chorus_core::permission::PermissionLevel;

const BOOLEAN: CommandEnum = CommandEnum::new("Boolean", values!["true", "false"]);

pub static DAYLOCK_COMMAND: CommandDefinition = CommandDefinition::new("daylock", "Locks and unlocks the day-night cycle", |context, args| {
    let lock = args.string("lock").is_none_or(|value| value == "true");
    context.state_mut().set_daylight_cycle(!lock);
    context.reply(if lock { "Day-Night cycle locked" } else { "Day-Night cycle unlocked" });
    Ok(())
})
.aliases(values!["alwaysday"])
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::enumeration("lock", BOOLEAN).optional()]]);
