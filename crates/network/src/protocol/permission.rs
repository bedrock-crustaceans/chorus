use bedrock::protocol::v662::enums::CommandPermissionLevel;
use bedrock::protocol::v898::packets::CommandPermissionLevelString;
use chorus_core::permission::PermissionLevel;

pub fn command_permission_level(level: PermissionLevel) -> CommandPermissionLevel {
    match level {
        PermissionLevel::Member => CommandPermissionLevel::Any,
        PermissionLevel::Operator => CommandPermissionLevel::GameDirectors,
        PermissionLevel::Admin => CommandPermissionLevel::Admin,
        PermissionLevel::Host => CommandPermissionLevel::Host,
        PermissionLevel::Owner => CommandPermissionLevel::Owner,
        PermissionLevel::Internal => CommandPermissionLevel::Internal,
    }
}

pub fn command_permission_level_string(level: PermissionLevel) -> CommandPermissionLevelString {
    match level {
        PermissionLevel::Member => CommandPermissionLevelString::Any,
        PermissionLevel::Operator => CommandPermissionLevelString::GameDirectors,
        PermissionLevel::Admin => CommandPermissionLevelString::Admin,
        PermissionLevel::Host => CommandPermissionLevelString::Host,
        PermissionLevel::Owner => CommandPermissionLevelString::Owner,
        PermissionLevel::Internal => CommandPermissionLevelString::Internal,
    }
}
