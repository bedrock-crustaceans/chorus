use crate::console::Console;
use crate::player::identity::PlayerIdentity;
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res};
use bevy_ecs::system::SystemParam;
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
            warn!(names = %names.join(", "), "authentication is off, any client can join under these names and get their permissions, grant by xuid or turn authentication on");
        }
    }
    commands.insert_resource(permissions);
}

#[derive(SystemParam)]
pub struct PlayerPermissions<'w, 's> {
    nodes: Option<Res<'w, Permissions>>,
    senders: Query<'w, 's, (Option<&'static PlayerIdentity>, Option<&'static CommandPermission>, Has<Console>)>,
}

impl PlayerPermissions<'_, '_> {
    pub fn level(&self, entity: Entity) -> PermissionLevel {
        match self.senders.get(entity) {
            Ok((_, _, true)) => PermissionLevel::Owner,
            Ok((_, Some(permission), _)) => permission.0,
            _ => PermissionLevel::Member,
        }
    }

    pub fn node(&self, entity: Entity, node: &str) -> Option<bool> {
        let (Some(identity), ..) = self.senders.get(entity).ok()? else {
            return None;
        };
        self.nodes.as_deref()?.resolve(identity.name(), identity.xuid(), node)
    }

    pub fn has(&self, entity: Entity, node: &str, fallback: PermissionLevel) -> bool {
        let level = self.level(entity);
        level >= PermissionLevel::Owner || self.node(entity, node).unwrap_or(level >= fallback)
    }
}
