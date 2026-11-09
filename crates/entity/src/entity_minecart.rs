use bevy_ecs::prelude::Component;
use std::collections::HashMap;

#[derive(Component)]
pub struct EntityMinecart {
    // NBT fields
    pub custom_display_tile: Option<bool>,
    pub display_block: Option<HashMap<String, nbtx::Value>>,
    pub display_offset: Option<i32>,
}
