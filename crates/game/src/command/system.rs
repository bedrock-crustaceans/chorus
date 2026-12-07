use crate::command::args::{CommandArgs, ParsedArgs};
use crate::command::command_definition::{CommandDefinition, CommandExecutor, CommandFlags};
use crate::command::command_message::CommandMessage;
use crate::command::context::CommandContext;
use crate::command::parameter::CommandOverload;
use crate::command::report::Report;
use crate::command::style::CommandStyle;
use atomicow::CowArc;
use bevy_ecs::prelude::{Entity, In, IntoSystem, World};
use bevy_ecs::system::SystemId;
use chorus_core::permission::PermissionLevel;
use crossbeam_channel::Sender;
use std::sync::Arc;

pub struct CommandInput<A> {
    pub sender: Entity,
    pub args: A,
    pub style: CommandStyle,
    console: bool,
    replies: Sender<String>,
}

impl<A> CommandInput<A> {
    pub fn reply(&self, text: impl Into<String>) {
        let _ = self.replies.send(text.into());
    }

    pub fn reply_report(&self, report: Report) {
        for line in report.into_lines() {
            self.reply(line);
        }
    }

    pub fn report(&self) -> Report {
        Report::new(self.style)
    }

    pub fn is_console(&self) -> bool {
        self.console
    }
}

type Register = Box<dyn FnOnce(&mut World) -> CommandExecutor>;

pub struct Command {
    name: String,
    description: String,
    aliases: Vec<String>,
    permission: PermissionLevel,
    flags: CommandFlags,
    style: CommandStyle,
    overloads: Vec<CommandOverload>,
    register: Option<Register>,
}

impl Command {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            aliases: Vec::new(),
            permission: PermissionLevel::Member,
            flags: CommandFlags::NOT_CHEAT,
            style: CommandStyle::Vanilla,
            overloads: Vec::new(),
            register: None,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn alias(mut self, alias: impl Into<String>) -> Self {
        self.aliases.push(alias.into());
        self
    }

    pub fn permission(mut self, permission: PermissionLevel) -> Self {
        self.permission = permission;
        self
    }

    pub fn flags(mut self, flags: CommandFlags) -> Self {
        self.flags = flags;
        self
    }

    pub fn style(mut self, style: CommandStyle) -> Self {
        self.style = style;
        self
    }

    pub fn run<A: CommandArgs, M>(mut self, system: impl IntoSystem<In<CommandInput<A>>, Result<(), CommandMessage>, M> + 'static) -> Self {
        self.overloads = A::overloads();
        self.register = Some(Box::new(move |world: &mut World| {
            let id = world.register_system(system);
            CommandExecutor::System(Arc::new(move |context: &mut CommandContext, parsed: &ParsedArgs| run_typed(id, context, parsed)))
        }));
        self
    }

    pub fn build(self, world: &mut World) -> CommandDefinition {
        let execute = match self.register {
            Some(register) => register(world),
            None => CommandExecutor::Function(|_, _| Err("This command has no executor.".into())),
        };
        CommandDefinition {
            name: CowArc::Owned(self.name.into()),
            description: CowArc::Owned(self.description.into()),
            aliases: CowArc::Owned(self.aliases.into_iter().map(|alias| CowArc::Owned(alias.into())).collect::<Vec<_>>().into()),
            permission: self.permission,
            flags: self.flags,
            style: self.style,
            overloads: CowArc::Owned(self.overloads.into()),
            chained_subcommands: CowArc::Static(&[]),
            execute,
        }
    }
}

fn run_typed<A: CommandArgs>(id: SystemId<In<CommandInput<A>>, Result<(), CommandMessage>>, context: &mut CommandContext, parsed: &ParsedArgs) -> Result<(), CommandMessage> {
    let args = A::from_parsed(parsed)?;
    let (replies, received) = crossbeam_channel::unbounded();
    let input = CommandInput {
        sender: context.sender(),
        args,
        style: context.style(),
        console: context.is_console(),
        replies,
    };
    let result = context.world_mut().run_system_with(id, input).map_err(|error| error.to_string());
    for line in received.try_iter() {
        context.reply(line);
    }
    result?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::args::{CommandArgs, CommandPosition, CommandTarget, Coordinate};
    use crate::command::command_result::CommandResult;
    use crate::registry::command_registry::CommandRegistry;
    use bevy_ecs::prelude::{ResMut, Resource};

    #[derive(CommandArgs)]
    enum TpArgs {
        Position {
            destination: CommandPosition,
            #[literal("facing")]
            look_at: Option<CommandPosition>,
        },
        Player {
            target: CommandTarget,
        },
    }

    #[derive(Resource, Default)]
    struct Ran(Vec<String>);

    fn tp(In(input): In<CommandInput<TpArgs>>, mut ran: ResMut<Ran>) -> Result<(), CommandMessage> {
        let line = match &input.args {
            TpArgs::Position { destination, look_at } => format!("{:?} {}", destination.x, look_at.is_some()),
            TpArgs::Player { target } if target.0 == "nobody" => return Err("No such player".into()),
            TpArgs::Player { target } => target.0.clone(),
        };
        ran.0.push(line);
        input.reply("done");
        Ok(())
    }

    #[test]
    fn a_typed_command_parses_each_overload_into_its_variant() {
        let mut world = World::new();
        world.init_resource::<Ran>();
        let definition = Command::new("tp2").alias("teleport2").run(tp).build(&mut world);
        assert_eq!(definition.overloads.len(), 2);
        assert_eq!(&*definition.aliases[0], "teleport2");
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(definition);
        world.insert_resource(registry);
        let sender = world.spawn_empty().id();

        for line in ["/tp2 1 2 3", "/tp2 ~ ~ ~ facing 0 0 0", "/teleport2 Steve"] {
            assert_eq!(CommandRegistry::dispatch(&mut CommandContext::new(&mut world, sender), line), CommandResult::Succeeded);
        }
        assert_eq!(
            CommandRegistry::dispatch(&mut CommandContext::new(&mut world, sender), "/tp2 nobody"),
            CommandResult::Failed("No such player".into())
        );
        assert_eq!(
            world.resource::<Ran>().0,
            vec![format!("{:?} false", Coordinate::Absolute(1.0)), format!("{:?} true", Coordinate::Relative(0.0)), "Steve".to_owned()]
        );
    }
}
