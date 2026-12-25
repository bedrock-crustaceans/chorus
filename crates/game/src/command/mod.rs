pub mod args;
pub mod command_definition;
pub mod command_message;
pub mod command_result;
pub mod context;
pub mod dispatch;
pub mod r#impl;
pub mod parameter;
pub mod permission;
pub mod report;
pub mod selector;
pub mod style;
pub mod sync;
pub mod system;
pub mod targets;

pub use system::{Command, CommandInput};

use crate::registry::command_registry::{CommandRegistry, SoftEnumChanged};
use crate::schedule::{PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use dispatch::{CancelCommand, CommandExecuted, CommandIds, CommandLineReceived, CommandRequest, CommandRequested, CommandStage, dispatch_commands, has_pending_commands, request_commands};
use r#impl::locate::{deliver_locates, has_pending_locates};

pub struct CommandPlugin;

impl Plugin for CommandPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_init::<CommandRegistry>().register_all(r#impl::DEFINITIONS.iter().copied());
        app.init_resource::<CommandIds>()
            .add_message::<CommandLineReceived>()
            .add_message::<CommandRequested>()
            .add_message::<CommandRequest>()
            .add_message::<CancelCommand>()
            .add_message::<CommandExecuted>()
            .add_message::<SoftEnumChanged>()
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
                    dispatch::review_commands
                        .run_if(bevy_ecs::schedule::common_conditions::on_message::<CommandRequest>)
                        .in_set(CommandStage::Resolve),
                    (dispatch_commands.run_if(has_pending_commands), deliver_locates.run_if(has_pending_locates))
                        .chain()
                        .in_set(CommandStage::Apply),
                    (
                        r#impl::give::sync_item_enum,
                        r#impl::camera::sync_preset_enum,
                        sync::broadcast_command_updates,
                        CommandRegistry::emit_soft_enum_updates,
                    )
                        .chain()
                        .in_set(CommandStage::Done),
                ),
            )
            .add_systems(Players, sync::send_soft_enum_updates.after(CommandStage::Done).in_set(PlayerStage::Request));
    }
}
