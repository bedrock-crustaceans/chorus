use crate::command::command_message::CommandMessage;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandResult {
    Succeeded,
    Failed(CommandMessage),
    Invalid,
    Unknown,
    Denied,
    Cancelled(Option<String>),
    Ignored,
}
