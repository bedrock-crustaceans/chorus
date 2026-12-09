use crate::inventory::container::{ChestWindow, ContainerWindow, EnderChestWindow};
use crate::inventory::window::WindowBehaviors;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use chorus_vanilla_data::window_kind;
use std::sync::Arc;

pub struct ContainerWindowsPlugin;

impl Plugin for ContainerWindowsPlugin {
    fn build(&self, app: &mut App) {
        let mut windows = app.world_mut().resource_mut::<WindowBehaviors>();
        windows.register(window_kind::CHEST, Arc::new(ChestWindow));
        windows.register(window_kind::ENDER_CHEST, Arc::new(EnderChestWindow));
        windows.register(window_kind::HOPPER, Arc::new(ContainerWindow::new(ContainerType::Hopper)));
        windows.register(window_kind::DROPPER, Arc::new(ContainerWindow::new(ContainerType::Dropper)));
        windows.register(window_kind::DISPENSER, Arc::new(ContainerWindow::new(ContainerType::Dispenser)));
    }
}
