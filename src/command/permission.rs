use bevy_ecs::prelude::{Commands, Component, Res};
use chorus_core::config::PermissionConfig;
use chorus_core::permission::PermissionLevel;
use chorus_core::permission_nodes::{PERMISSIONS_PATH, Permissions};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandPermission(pub PermissionLevel);

pub fn command_node(name: &str) -> String {
    format!("chorus.command.{}", name.to_ascii_lowercase())
}

pub fn init_permissions(config: Res<PermissionConfig>, mut commands: Commands) {
    commands.insert_resource(Permissions::from_config(&config).load_from(PERMISSIONS_PATH));
}
