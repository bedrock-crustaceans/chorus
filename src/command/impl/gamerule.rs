use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::{RuleError, WorldState};
use crate::values;
use crate::world::announce::{broadcast, game_rules_changed};
use chorus_core::permission::PermissionLevel;

const GAME_RULES: CommandEnum = CommandEnum::new(
    "GameRule",
    values![
        "dodaylightcycle",
        "randomtickspeed",
        "keepinventory",
        "domobspawning",
        "pvp",
        "showcoordinates",
        "doweathercycle",
        "naturalregeneration"
    ],
);
const BOOLEAN: CommandEnum = CommandEnum::new("Boolean", values!["true", "false"]);

pub const GAMERULE_COMMAND: CommandDefinition = CommandDefinition::new("gamerule", "Sets or queries a game rule value", |context, args| {
    let rule = args.string("rule").unwrap_or_default().to_lowercase();
    let raw = args.string("boolValue").map(str::to_owned).or_else(|| args.int("intValue").map(|value| value.to_string()));

    let Some(raw) = raw else {
        let value = context.resource::<WorldState>().rule(&rule).ok_or_else(|| format!("Invalid game rule \"{rule}\"."))?;
        context.reply_translated(
            "commands.gamerule.query",
            vec![rule.clone(), value.to_string()],
            format!("Game rule {rule} is currently set to: {value}"),
        );
        return Ok(());
    };

    let previous = context.resource::<WorldState>().rule(&rule);
    let value = context.world_mut().resource_mut::<WorldState>().set_rule(&rule, &raw).map_err(|error| match error {
        RuleError::Unknown => format!("Invalid game rule \"{rule}\"."),
        RuleError::ExpectedBool => format!("The game rule \"{rule}\" needs true or false."),
        RuleError::ExpectedInt => format!("The game rule \"{rule}\" needs a whole number of 0 or more."),
    })?;
    if previous != Some(value) {
        broadcast(context.world_mut(), game_rules_changed(&[(&rule, value)]));
    }
    context.reply_translated(
        "commands.gamerule.success",
        vec![rule.clone(), value.to_string()],
        format!("Game rule {rule} has been updated to {value}"),
    );
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::enumeration("rule", GAME_RULES)],
    [CommandParameter::enumeration("rule", GAME_RULES), CommandParameter::enumeration("boolValue", BOOLEAN)],
    [CommandParameter::enumeration("rule", GAME_RULES), CommandParameter::new("intValue", ArgumentType::Int)],
]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::world_state::RULE_NAMES;

    #[test]
    fn rule_enum_matches_the_rules_the_world_knows() {
        let rules = GAME_RULES;
        let names: Vec<&str> = rules.values.iter().map(|value| value.as_ref()).collect();
        assert_eq!(names, RULE_NAMES);
    }
}
