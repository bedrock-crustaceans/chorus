pub mod args;
pub mod command_definition;
pub mod command_result;
pub mod context;
pub mod dispatch;
pub mod r#impl;
pub mod parameter;
pub mod permission;
pub mod report;
pub mod style;

use crate::registry::command_registry::{CommandRegistry, SoftEnumChangedMessage};
use crate::schedule::{PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use dispatch::{
    CancelCommand, CommandExecutedMessage, CommandIds, CommandPreprocessMessage, CommandRequest, CommandRequestedMessage, CommandStage, dispatch_commands, has_pending_commands, request_commands,
};
use r#impl::locate::{deliver_locates, has_pending_locates};

pub struct CommandPlugin;

impl Plugin for CommandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CommandIds>()
            .add_message::<CommandPreprocessMessage>()
            .add_message::<CommandRequestedMessage>()
            .add_message::<CommandRequest>()
            .add_message::<CancelCommand>()
            .add_message::<CommandExecutedMessage>()
            .add_message::<SoftEnumChangedMessage>()
            .configure_sets(
                Players,
                (CommandStage::Request, CommandStage::Resolve, CommandStage::Apply, CommandStage::Done)
                    .chain()
                    .in_set(PlayerStage::Request),
            )
            .configure_sets(Players, CommandStage::Done.before(crate::chat::ChatStage::Request))
            .add_systems(
                Players,
                (
                    request_commands.in_set(CommandStage::Request),
                    (dispatch_commands.run_if(has_pending_commands), deliver_locates.run_if(has_pending_locates))
                        .chain()
                        .in_set(CommandStage::Apply),
                    (crate::vanilla::commands::broadcast_command_updates, CommandRegistry::emit_soft_enum_updates)
                        .chain()
                        .in_set(CommandStage::Done),
                ),
            );
    }
}
