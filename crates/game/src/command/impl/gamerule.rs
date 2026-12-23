use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::level::world_state::RuleError;
use crate::values;
use chorus_core::permission::PermissionLevel;

const GAME_RULES: CommandEnum = CommandEnum::new(
    "GameRule",
    values![
        "dodaylightcycle",
        "randomtickspeed",
        "keepinventory",
        "domobspawning",
        "domobloot",
        "pvp",
        "showcoordinates",
        "showtags",
        "doweathercycle",
        "naturalregeneration",
        "recipesunlock",
        "playerssleepingpercentage",
        "respawnblocksexplode",
        "locatorbar"
    ],
);
const BOOLEAN: CommandEnum = CommandEnum::new("Boolean", values!["true", "false"]);

pub const GAMERULE_COMMAND: CommandDefinition = CommandDefinition::new("gamerule", "Sets or queries a game rule value", |context, args| {
    let rule = args.string("rule").unwrap_or_default().to_lowercase();
    let raw = args.string("boolValue").map(str::to_owned).or_else(|| args.int("intValue").map(|value| value.to_string()));

    let Some(raw) = raw else {
        let value = context.state().rule(&rule).ok_or_else(|| format!("Invalid game rule \"{rule}\"."))?;
        context.reply_translated(
            "commands.gamerule.query",
            vec![rule.clone(), value.to_string()],
            format!("Game rule {rule} is currently set to: {value}"),
        );
        return Ok(());
    };

    let value = context.state_mut().set_rule(&rule, &raw).map_err(|error| match error {
        RuleError::Unknown => format!("Invalid game rule \"{rule}\"."),
        RuleError::ExpectedBool => format!("The game rule \"{rule}\" needs true or false."),
        RuleError::ExpectedInt => format!("The game rule \"{rule}\" needs a whole number of 0 or more."),
    })?;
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
    use crate::command::context::CommandContext;
    use crate::command::permission::CommandPermission;
    use crate::level::world_state::{RULE_NAMES, WorldState};
    use crate::player::identity::PlayerIdentity;
    use crate::registry::command_registry::CommandRegistry;
    use crate::world::test_levels::{SECOND, two_levels};
    use chorus_core::config::PermissionConfig;
    use chorus_core::permission_nodes::Permissions;

    #[test]
    fn rule_enum_matches_the_rules_the_world_knows() {
        let rules = GAME_RULES;
        let names: Vec<&str> = rules.values.iter().map(|value| value.as_ref()).collect();
        assert_eq!(names, RULE_NAMES);
    }

    #[test]
    fn a_player_changes_only_the_rules_of_their_own_level() {
        let (mut world, first, second) = two_levels();
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(GAMERULE_COMMAND);
        world.insert_resource(registry);
        world.insert_resource(Permissions::from_config(&PermissionConfig::default()));
        let player = world.spawn((PlayerIdentity::new("Steve".into(), String::new(), None), CommandPermission(PermissionLevel::Operator), SECOND)).id();

        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/gamerule keepinventory true");

        assert!(world.get::<WorldState>(second).unwrap().rules.keep_inventory);
        assert!(!world.get::<WorldState>(first).unwrap().rules.keep_inventory);
    }
}
