use bedrock::auth::ClientData;
use bevy_ecs::prelude::Component;

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct PlayerDevice {
    pub claimed_os: i32,
    pub claimed_input_mode: i32,
    pub claimed_default_input_mode: i32,
    pub claimed_model: String,
}

impl PlayerDevice {
    pub fn from_client_data(client_data: &ClientData) -> Self {
        Self {
            claimed_os: client_data.device_os,
            claimed_input_mode: client_data.current_input_mode,
            claimed_default_input_mode: client_data.default_input_mode,
            claimed_model: client_data.device_model.clone(),
        }
    }
}
