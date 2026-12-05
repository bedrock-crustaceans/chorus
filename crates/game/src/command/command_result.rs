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
