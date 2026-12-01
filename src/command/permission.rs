use bevy_ecs::prelude::{Commands, Component, Res};
use chorus_core::config::{PermissionConfig, ServerConfig};
use chorus_core::permission::PermissionLevel;
use chorus_core::permission_nodes::{PERMISSIONS_PATH, Permissions, is_xuid};
use tracing::warn;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandPermission(pub PermissionLevel);

pub fn command_node(name: &str) -> String {
    format!("chorus.command.{}", name.to_ascii_lowercase())
}

pub fn init_permissions(config: Res<PermissionConfig>, server: Option<Res<ServerConfig>>, mut commands: Commands) {
    let permissions = Permissions::from_config(&config).load_from(PERMISSIONS_PATH);
    if server.is_some_and(|server| !server.authentication) {
        let mut names: Vec<&str> = permissions.name_keys();
        names.extend(config.players.keys().map(String::as_str).filter(|key| !is_xuid(key)));
        names.sort_unstable();
        names.dedup();
        if !names.is_empty() {
            warn!(
                "authentication is off, so any client can join as these names and receive their permissions: {}. Grant by xuid or turn authentication on",
                names.join(", ")
            );
        }
    }
    commands.insert_resource(permissions);
}
