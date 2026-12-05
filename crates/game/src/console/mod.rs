use crate::command::dispatch::CommandRequested;
use crate::command::parameter::{ArgumentType, CommandParameter, ParameterKind};
use crate::registry::command_registry::CommandRegistry;
use bevy_app::{App, AppExit, Plugin, PreUpdate, Startup};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, DetectChanges, Res, ResMut, Resource};
use bevy_ecs::system::Local;
use std::io::IsTerminal;
use tracing::{info, warn};

pub use chorus_server::console::*;

#[derive(Component)]
pub struct Console;

#[derive(Resource)]
pub struct ConsoleSender(pub Entity);

#[derive(Resource, Clone)]
pub struct ConsoleHandle {
    pub entity: Entity,
    pub output: ConsoleOutput,
}

impl ConsoleHandle {
    pub fn drain(&self) -> impl Iterator<Item = String> + '_ {
        self.output.drain()
    }
}

#[derive(Resource, Default)]
struct ConsoleInput {
    terminal: bool,
    pending: Vec<u8>,
    closed: bool,
}

pub struct ConsolePlugin {
    pub stdin: bool,
}

impl Default for ConsolePlugin {
    fn default() -> Self {
        Self { stdin: true }
    }
}

impl ConsolePlugin {
    pub fn embedded() -> Self {
        Self { stdin: false }
    }
}

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConsoleInput>().init_resource::<ConsoleOutput>();

        let console = app.world_mut().spawn(Console).id();
        let output = app.world().resource::<ConsoleOutput>().clone();
        app.insert_resource(ConsoleSender(console)).insert_resource(ConsoleHandle { entity: console, output });

        if self.stdin {
            app.add_systems(Startup, setup_console).add_systems(PreUpdate, (read_console, handle_interrupt, sync_completions));
        }
    }
}

fn setup_console(mut input: ResMut<ConsoleInput>) {
    if std::io::stdin().is_terminal() {
        match prompt::start(std::io::stdout().is_terminal()) {
            Ok(()) => {
                input.terminal = true;
                let hook = std::panic::take_hook();
                std::panic::set_hook(Box::new(move |info| {
                    prompt::stop();
                    hook(info);
                }));
            }
            Err(err) => warn!("failed to set up the console prompt, falling back to plain input: {err}"),
        }
    }
    if !install_interrupt_handler() {
        warn!("failed to install the interrupt handler, ctrl+c will exit without saving");
    }
}

fn read_console(mut input: ResMut<ConsoleInput>, sender: Option<Res<ConsoleSender>>, mut writer: MessageWriter<CommandRequested>) {
    let Some(sender) = sender else { return };
    if input.terminal {
        for line in prompt::read() {
            match line {
                prompt::Input::Line(line) => {
                    writer.write(CommandRequested { entity: sender.0, line });
                }
                prompt::Input::Interrupt => interrupt(),
            }
        }
        return;
    }
    if input.closed {
        return;
    }
    let mut buffer = [0u8; 4096];
    loop {
        match read_available(&mut buffer) {
            Some(0) => break,
            Some(read) => input.pending.extend_from_slice(&buffer[..read]),
            None => {
                input.closed = true;
                break;
            }
        }
    }

    while let Some(end) = input.pending.iter().position(|&byte| byte == b'\n') {
        let line: Vec<u8> = input.pending.drain(..=end).collect();
        let line = String::from_utf8_lossy(&line);
        let line = line.trim();
        if !line.is_empty() {
            writer.write(CommandRequested {
                entity: sender.0,
                line: line.to_owned(),
            });
        }
    }
}

fn sync_completions(registry: Option<Res<CommandRegistry>>, input: Res<ConsoleInput>) {
    if let Some(registry) = registry.filter(|registry| input.terminal && registry.is_changed()) {
        prompt::set_completions(completions(&registry));
    }
}

fn completions(registry: &CommandRegistry) -> complete::Completions {
    let command_names: Vec<String> = registry.commands().map(|command| command.name.to_string()).collect();
    let commands = registry
        .commands()
        .map(|command| complete::CompletionCommand {
            names: std::iter::once(command.name.to_string()).chain(command.aliases.iter().map(|alias| alias.to_string())).collect(),
            overloads: command
                .overloads
                .iter()
                .map(|overload| overload.parameters.iter().map(|parameter| completion_param(parameter, registry, &command_names)).collect())
                .collect(),
        })
        .collect();
    complete::Completions::new(commands)
}

fn completion_param(parameter: &CommandParameter, registry: &CommandRegistry, command_names: &[String]) -> complete::CompletionParam {
    let values = match &parameter.kind {
        ParameterKind::Enum(values) => Some(values.values.iter().map(|value| value.to_string()).collect()),
        ParameterKind::Literal(word) => Some(vec![word.to_string()]),
        ParameterKind::SoftEnum(name, _) => Some(registry.soft_enum(name).map(|values| values.iter().cloned().collect()).unwrap_or_default()),
        ParameterKind::CommandName => Some(command_names.to_vec()),
        ParameterKind::Argument(_) | ParameterKind::Postfix(_) => None,
    };
    let width = match &parameter.kind {
        ParameterKind::Argument(ArgumentType::Position | ArgumentType::BlockPosition) => Some(3),
        ParameterKind::Argument(ArgumentType::Message | ArgumentType::RawText | ArgumentType::Json | ArgumentType::Command) => None,
        _ => Some(1),
    };
    complete::CompletionParam { values, width }
}

fn handle_interrupt(mut exit: MessageWriter<AppExit>, mut handled: Local<bool>) {
    if !*handled && interrupted() {
        *handled = true;
        info!("stopping, press ctrl+c again to exit without saving");
        exit.write(AppExit::Success);
    }
}
