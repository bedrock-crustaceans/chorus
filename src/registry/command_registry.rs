use crate::command::args;
use crate::command::command_definition::CommandDefinition;
use crate::command::context::CommandContext;
use crate::command::r#impl::DEFINITIONS;
use crate::command::parameter::{COMMAND_NAME_ENUM, ParameterKind};
use crate::command::permission::command_node;
use atomicow::CowArc;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::prelude::{Commands, ResMut, Resource};
use indexmap::{IndexMap, IndexSet};
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, info, warn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandResult {
    Succeeded,
    Failed(String),
    Invalid,
    Unknown,
    Denied,
    Cancelled(Option<String>),
    Ignored,
}

#[derive(Resource, Default)]
pub struct CommandRegistry {
    commands: Vec<CowArc<'static, CommandDefinition>>,
    index: HashMap<String, usize>,
    soft_enums: IndexMap<String, IndexSet<String>>,
    soft_enum_updates: Vec<(String, Vec<String>, SoftEnumChange)>,
    commands_changed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoftEnumChange {
    Replace,
    Add,
    Remove,
}

#[derive(Message, Clone, Debug)]
pub struct SoftEnumChangedMessage {
    pub name: String,
    pub values: Vec<String>,
    pub change: SoftEnumChange,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    #[tracing::instrument(name = "registry", skip_all)]
    pub fn init(mut commands: Commands) {
        let mut registry = Self::new();

        registry.register_all(DEFINITIONS.iter().copied());

        commands.insert_resource(registry);
    }

    pub fn register<C>(&mut self, command: C)
    where
        C: Into<CowArc<'static, CommandDefinition>>,
    {
        let command = command.into();
        let name = command.name.to_ascii_lowercase();
        let replaced = self.index.get(&name).copied().filter(|&existing| self.commands[existing].name.eq_ignore_ascii_case(&command.name));
        let position = match replaced {
            Some(existing) => {
                self.index.retain(|_, position| *position != existing);
                self.commands[existing] = command.clone();
                existing
            }
            None => {
                self.commands.push(command.clone());
                self.commands.len() - 1
            }
        };

        if let Some(&other) = self.index.get(&name).filter(|&&other| other != position) {
            warn!("command {:?} takes over an alias of {:?}", command.name, self.commands[other].name);
        }
        self.index.insert(name, position);
        for alias in command.aliases.iter() {
            let alias = alias.to_ascii_lowercase();
            match self.index.get(&alias) {
                Some(&other) if other != position => warn!("alias {alias:?} of {:?} is already used by {:?}, ignored", command.name, self.commands[other].name),
                _ => {
                    self.index.insert(alias, position);
                }
            }
        }
        for parameter in command.overloads.iter().flat_map(|overload| overload.parameters.iter()) {
            if let ParameterKind::SoftEnum(name, defaults) = &parameter.kind {
                self.soft_enums.entry(name.to_string()).or_default().extend(defaults.iter().map(|default| default.to_string()));
            }
        }

        debug!("registered command {:?}", command.name);

        self.commands_changed = true;
    }

    pub fn register_dynamic(&mut self, command: CommandDefinition) {
        self.register(Arc::new(command));
    }

    pub fn take_commands_changed(&mut self) -> bool {
        std::mem::take(&mut self.commands_changed)
    }

    pub fn register_all<I, C>(&mut self, commands: I)
    where
        I: IntoIterator<Item = C>,
        C: Into<CowArc<'static, CommandDefinition>>,
    {
        let before = self.commands.len();

        for command in commands {
            self.register(command);
        }

        info!("registered {} commands", self.commands.len() - before);
    }

    pub fn get(&self, name: &str) -> Option<&CommandDefinition> {
        self.index.get(&name.to_ascii_lowercase()).and_then(|&position| self.commands.get(position).map(|c| c.as_ref()))
    }

    pub fn commands(&self) -> impl Iterator<Item = &CommandDefinition> {
        self.commands.iter().map(|c| c.as_ref())
    }

    pub fn soft_enum(&self, name: &str) -> Option<&IndexSet<String>> {
        self.soft_enums.get(name)
    }

    pub fn find_enum(&self, enum_name: &str, text: &str) -> Option<String> {
        if enum_name == COMMAND_NAME_ENUM {
            return self.index.get_key_value(&text.to_ascii_lowercase()).map(|(name, _)| name.clone());
        }
        self.soft_enums.get(enum_name)?.iter().find(|value| value.eq_ignore_ascii_case(text)).cloned()
    }

    pub fn set_soft_enum(&mut self, name: impl Into<String>, values: impl IntoIterator<Item = impl Into<String>>) {
        let (name, values): (String, Vec<String>) = (name.into(), values.into_iter().map(Into::into).collect());
        self.soft_enums.insert(name.clone(), values.iter().cloned().collect());
        self.soft_enum_updates.push((name, values, SoftEnumChange::Replace));
    }

    pub fn add_soft_enum_values(&mut self, name: impl Into<String>, values: impl IntoIterator<Item = impl Into<String>>) {
        let name = name.into();
        let existing = self.soft_enums.entry(name.clone()).or_default();
        let added: Vec<String> = values.into_iter().map(Into::into).filter(|value| existing.insert(value.clone())).collect();
        if added.is_empty() {
            return;
        }
        self.soft_enum_updates.push((name, added, SoftEnumChange::Add));
    }

    pub fn remove_soft_enum_values(&mut self, name: impl Into<String>, values: impl IntoIterator<Item = impl Into<String>>) {
        let name = name.into();
        let Some(existing) = self.soft_enums.get_mut(&name) else { return };
        let removed: Vec<String> = values.into_iter().map(Into::into).filter(|value| existing.shift_remove(value)).collect();
        if removed.is_empty() {
            return;
        }
        self.soft_enum_updates.push((name, removed, SoftEnumChange::Remove));
    }

    pub fn emit_soft_enum_updates(mut registry: ResMut<CommandRegistry>, mut writer: MessageWriter<SoftEnumChangedMessage>) {
        for (name, values, change) in std::mem::take(&mut registry.soft_enum_updates) {
            writer.write(SoftEnumChangedMessage { name, values, change });
        }
    }

    pub fn soft_enums(&self) -> &IndexMap<String, IndexSet<String>> {
        &self.soft_enums
    }

    pub fn dispatch(context: &mut CommandContext, line: &str) -> CommandResult {
        let line = line.trim().trim_start_matches('/');
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if name.is_empty() {
            return CommandResult::Ignored;
        }

        let registry = context.registry();
        let command = registry.get(name).cloned();
        let Some(command) = command else {
            context.reply(format!("§cUnknown command: {name}. Please check that the command exists and that you have permission to use it."));
            return CommandResult::Unknown;
        };
        context.set_style(command.style);
        let level = context.permission_level();
        if !context.can_use(&command_node(&command.name), command.permission) {
            context.reply(format!("§cYou don't have permission to use /{}.", command.name));
            return CommandResult::Denied;
        }

        let parsed = match args::parse(&command.name, &command.overloads, rest, context.registry(), level) {
            Ok(parsed) => parsed,
            Err(error) => {
                context.reply(format!("§cSyntax error: {}", error.message));
                for usage in error.usages {
                    context.reply(format!("§7Usage: {usage}"));
                }
                return CommandResult::Invalid;
            }
        };

        match (command.execute)(context, &parsed) {
            Ok(()) => CommandResult::Succeeded,
            Err(err) => {
                context.reply(format!("§c{err}"));
                CommandResult::Failed(err.to_string())
            }
        }
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::CommandRegistry;
    use crate::command::command_definition::CommandDefinition;
    use crate::command::context::CommandContext;
    use crate::command::permission::CommandPermission;
    use crate::player::identity::PlayerIdentity;
    use bevy_ecs::prelude::{Entity, Resource, World};
    use chorus_core::config::PermissionConfig;
    use chorus_core::permission::PermissionLevel;
    use chorus_core::permission_nodes::Permissions;

    #[derive(Resource)]
    struct Ran;

    fn probe() -> CommandDefinition {
        CommandDefinition::new("probe", "probe", |context, _| {
            context.world_mut().insert_resource(Ran);
            Ok(())
        })
        .permission(PermissionLevel::Operator)
    }

    fn world_with(level: PermissionLevel, permissions: &str) -> (World, Entity) {
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(probe());
        let mut world = World::new();
        world.insert_resource(registry);
        let mut table: toml::Table = toml::from_str(permissions).unwrap();
        let config: PermissionConfig = table.remove("permissions").map_or_else(PermissionConfig::default, |section| section.try_into().unwrap());
        world.insert_resource(Permissions::from_config(&config));
        let player = world.spawn((PlayerIdentity::new("Steve".into(), String::new(), None), CommandPermission(level))).id();
        (world, player)
    }

    fn ran_after(level: PermissionLevel, permissions: &str) -> bool {
        let (mut world, player) = world_with(level, permissions);
        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/probe");
        world.contains_resource::<Ran>()
    }

    #[test]
    fn runtime_registered_commands_dispatch_and_are_in_the_packet() {
        let (mut world, player) = world_with(PermissionLevel::Operator, "");
        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/probe");

        assert!(world.contains_resource::<Ran>());
        assert!(
            crate::vanilla::commands::available_commands(world.resource::<CommandRegistry>())
                .commands
                .iter()
                .any(|command| command.name == "probe")
        );
    }

    #[test]
    fn registering_a_name_again_replaces_the_command() {
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(probe());
        registry.register_dynamic(probe());

        assert_eq!(registry.commands().count(), 1);
        assert_eq!(crate::vanilla::commands::available_commands(&registry).commands.len(), 1);
    }

    #[test]
    fn colliding_aliases_never_replace_another_command() {
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(CommandDefinition::new("teleport", "teleport", |_, _| Ok(())).aliases(&[atomicow::CowArc::Static("tp")]));
        registry.register_dynamic(CommandDefinition::new("tp", "tp", |_, _| Ok(())));
        registry.register_dynamic(CommandDefinition::new("other", "other", |_, _| Ok(())).aliases(&[atomicow::CowArc::Static("teleport")]));

        assert_eq!(registry.commands().count(), 3);
        assert_eq!(&*registry.get("tp").unwrap().name, "tp");
        assert_eq!(&*registry.get("teleport").unwrap().name, "teleport");
    }

    #[test]
    fn nodes_layer_over_the_permission_level() {
        assert!(ran_after(PermissionLevel::Operator, ""));
        assert!(!ran_after(PermissionLevel::Member, ""));
        assert!(ran_after(PermissionLevel::Member, "[permissions.groups]\ndefault = [\"chorus.command.*\"]"));
        assert!(!ran_after(PermissionLevel::Operator, "[permissions.groups]\ndefault = [\"-chorus.command.probe\"]"));
        assert!(!ran_after(PermissionLevel::Admin, "[permissions.players]\nsteve = { nodes = [\"-chorus.command.*\"] }"));
        assert!(ran_after(PermissionLevel::Owner, "[permissions.groups]\ndefault = [\"-*\"]"));
    }

    #[test]
    fn the_permission_command_changes_what_a_player_can_run() {
        let (mut world, player) = world_with(PermissionLevel::Member, "[permissions.groups]\nbuilders = [\"chorus.command.probe\"]");
        let admin = world.spawn((PlayerIdentity::new("Root".into(), String::new(), None), CommandPermission(PermissionLevel::Admin))).id();
        world.resource_mut::<CommandRegistry>().register_all(crate::command::r#impl::DEFINITIONS.iter().copied());

        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/probe");
        assert!(!world.contains_resource::<Ran>());

        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/permission group add Steve builders");
        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, admin), "/permission group add Steve builders");
        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, admin), "/permission grant Steve chorus.command.probe");
        assert_eq!(world.resource::<Permissions>().resolve("Steve", "", "chorus.command.probe"), Some(true));

        CommandRegistry::dispatch(&mut CommandContext::new(&mut world, player), "/probe");
        assert!(world.contains_resource::<Ran>());
    }
}
