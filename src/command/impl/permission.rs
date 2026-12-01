use crate::command::args::CommandArgs;
use crate::command::command_definition::CommandDefinition;
use crate::command::context::CommandContext;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::player::identity::PlayerIdentity;
use chorus_core::permission::PermissionLevel;
use chorus_core::permission_nodes::Permissions;

const CHECK: usize = 0;
const GRANT: usize = 1;
const REVOKE: usize = 2;
const GROUP_ADD: usize = 3;
const GROUP_REMOVE: usize = 4;
const LIST: usize = 5;

pub const PERMISSION_COMMAND: CommandDefinition = CommandDefinition::new("permission", "Inspects and changes permission nodes and groups", |context, args| {
    let player = args.string("player").ok_or("missing player")?.to_owned();
    let xuid = xuid_of(context, &player);
    let permissions = context.world_mut().get_resource_mut::<Permissions>().ok_or("permissions are not available")?.into_inner();
    let key = match args.overload() {
        GRANT | REVOKE | GROUP_ADD | GROUP_REMOVE if !xuid.is_empty() => {
            permissions.adopt(&player, &xuid).map_err(|err| err.to_string())?;
            xuid.clone()
        }
        _ => player.clone(),
    };

    let message = match args.overload() {
        CHECK => {
            let node = node(args)?;
            match permissions.resolve(&player, &xuid, node) {
                Some(true) => format!("{player} is allowed {node}"),
                Some(false) => format!("{player} is denied {node}"),
                None => format!("{node} is not set for {player}, the command permission level applies"),
            }
        }
        GRANT => {
            let node = node(args)?;
            permissions.grant(&key, node).map_err(|err| err.to_string())?;
            match permissions.resolve(&player, &xuid, node) {
                Some(true) => format!("Granted {node} to {player}"),
                _ => format!("Stored {node} for {player}, but a config or group rule still overrides it"),
            }
        }
        REVOKE => {
            let node = node(args)?;
            permissions.revoke(&key, node).map_err(|err| err.to_string())?;
            match permissions.resolve(&player, &xuid, node) {
                Some(false) => format!("Revoked {node} from {player}"),
                _ => format!("Stored the revoke of {node} for {player}, but a config or group rule still overrides it"),
            }
        }
        GROUP_ADD => {
            let group = group(args)?;
            match permissions.add_group(&key, group)? {
                true => format!("Added {player} to {group}"),
                false => format!("{player} is already in {group}"),
            }
        }
        GROUP_REMOVE => {
            let group = group(args)?;
            match permissions.remove_group(&key, group)? {
                true => format!("Removed {player} from {group}"),
                false => format!("{player} is not in {group}"),
            }
        }
        LIST => {
            let nodes = permissions.nodes_of(&player, &xuid);
            let groups = permissions.groups_of(&player, &xuid);
            format!(
                "{player}: nodes [{}], groups [{}]",
                if nodes.is_empty() { "none".to_owned() } else { nodes.join(", ") },
                if groups.is_empty() { "none".to_owned() } else { groups.join(", ") },
            )
        }
        _ => return Err("unknown subcommand".to_owned()),
    };

    context.reply(message);
    Ok(())
})
.aliases(crate::values!["perm"])
.permission(PermissionLevel::Admin)
.overloads(crate::overloads![
    [
        CommandParameter::literal("check"),
        CommandParameter::new("player", ArgumentType::String),
        CommandParameter::new("node", ArgumentType::String)
    ],
    [
        CommandParameter::literal("grant"),
        CommandParameter::new("player", ArgumentType::String),
        CommandParameter::new("node", ArgumentType::String)
    ],
    [
        CommandParameter::literal("revoke"),
        CommandParameter::new("player", ArgumentType::String),
        CommandParameter::new("node", ArgumentType::String)
    ],
    [
        CommandParameter::literal("group"),
        CommandParameter::literal("add"),
        CommandParameter::new("player", ArgumentType::String),
        CommandParameter::new("group", ArgumentType::String),
    ],
    [
        CommandParameter::literal("group"),
        CommandParameter::literal("remove"),
        CommandParameter::new("player", ArgumentType::String),
        CommandParameter::new("group", ArgumentType::String),
    ],
    [CommandParameter::literal("list"), CommandParameter::new("player", ArgumentType::String)],
]);

fn node(args: &CommandArgs) -> Result<&str, String> {
    args.string("node").ok_or_else(|| "missing node".to_owned())
}

fn group(args: &CommandArgs) -> Result<&str, String> {
    args.string("group").ok_or_else(|| "missing group".to_owned())
}

fn xuid_of(context: &mut CommandContext, name: &str) -> String {
    context
        .world_mut()
        .query::<&PlayerIdentity>()
        .iter(context.world())
        .find(|identity| identity.name().eq_ignore_ascii_case(name))
        .map_or_else(String::new, |identity| identity.xuid().to_owned())
}
