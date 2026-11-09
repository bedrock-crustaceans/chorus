use bevy_ecs::prelude::Component;

#[derive(Component)]
pub struct Timer {
    // NBT fields
    pub time_stamp: i64,
    pub has_executed: bool,
    pub count_time: i32,
}
