use crate::command::command_result::CommandResult;
use crate::command::context::CommandContext;
use crate::console::Console;
use crate::network::session::Session;
use crate::registry::command_registry::CommandRegistry;
use bevy_ecs::message::{MessageReader, MessageWriter, Messages};
use bevy_ecs::prelude::{Entity, Message, Or, Query, Res, ResMut, Resource, With, World};
use bevy_ecs::schedule::SystemSet;
use std::collections::HashMap;

#[derive(Message)]
pub struct CommandRequested {
    pub entity: Entity,
    pub line: String,
}

#[derive(Message, Clone, Debug)]
pub struct CommandLineReceived {
    pub entity: Entity,
    pub line: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandId(pub u64);

#[derive(Resource, Default)]
pub struct CommandIds(u64);

impl CommandIds {
    pub fn allocate(&mut self) -> CommandId {
        self.0 += 1;
        CommandId(self.0)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandStage {
    Request,
    Resolve,
    Apply,
    Done,
}

#[derive(Message, Clone, Debug)]
pub struct CommandRequest {
    pub id: CommandId,
    pub entity: Entity,
    pub line: String,
}

#[derive(Message, Clone, Debug)]
pub struct CancelCommand {
    pub id: CommandId,
    pub reason: Option<String>,
}

#[derive(Message, Clone, Debug)]
pub struct CommandExecuted {
    pub id: CommandId,
    pub sender: Entity,
    pub line: String,
    pub result: CommandResult,
}

pub fn has_pending_commands(messages: Res<Messages<CommandRequest>>) -> bool {
    !messages.is_empty()
}

type CommandSender = Or<(With<Session>, With<Console>)>;

pub fn request_commands(mut reader: MessageReader<CommandRequested>, senders: Query<Entity, CommandSender>, mut ids: ResMut<CommandIds>, mut writer: MessageWriter<CommandRequest>) {
    for request in reader.read().filter(|request| senders.contains(request.entity)) {
        writer.write(CommandRequest {
            id: ids.allocate(),
            entity: request.entity,
            line: request.line.clone(),
        });
    }
}

pub fn dispatch_commands(world: &mut World) {
    let requests: Vec<CommandRequest> = world.resource_mut::<Messages<CommandRequest>>().drain().collect();
    let mut vetoes: HashMap<CommandId, Option<String>> = HashMap::new();
    for veto in world.resource_mut::<Messages<CancelCommand>>().drain() {
        let reason = vetoes.entry(veto.id).or_default();
        if reason.is_none() {
            *reason = veto.reason;
        }
    }

    for request in requests {
        let mut context = CommandContext::new(world, request.entity);
        let result = match vetoes.remove(&request.id) {
            Some(reason) => {
                if let Some(reason) = &reason {
                    context.reply(reason.clone());
                }
                CommandResult::Cancelled(reason)
            }
            None => CommandRegistry::dispatch(&mut context, &request.line),
        };

        world.write_message(CommandExecuted {
            id: request.id,
            sender: request.entity,
            line: request.line,
            result,
        });
    }
}

impl crate::request::Request for CommandRequest {
    type Cancel = CancelCommand;

    fn cancel(&self, reason: Option<String>) -> CancelCommand {
        CancelCommand { id: self.id, reason }
    }
}

#[derive(bevy_ecs::prelude::EntityEvent, Clone, Debug)]
pub struct CommandAttempt {
    #[event_target]
    pub entity: Entity,
    pub id: CommandId,
    pub line: String,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(CommandAttempt);

pub fn review_commands(world: &mut World, mut cursor: bevy_ecs::prelude::Local<bevy_ecs::message::MessageCursor<CommandRequest>>) {
    let requests: Vec<CommandRequest> = cursor.read(world.resource::<Messages<CommandRequest>>()).cloned().collect();
    for request in requests {
        let mut attempt = CommandAttempt {
            entity: request.entity,
            id: request.id,
            line: request.line,
            cancelled: None,
        };
        world.trigger_ref(&mut attempt);
        if let Some(reason) = attempt.cancelled {
            world.write_message(CancelCommand { id: request.id, reason });
        }
    }
}
