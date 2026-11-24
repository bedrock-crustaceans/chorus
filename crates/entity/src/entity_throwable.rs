use bevy_ecs::prelude::Component;

#[derive(Component)]
pub struct EntityThrowable {
    pub in_ground: bool,
    pub owner_id: i64,
    pub shake: bool,
}
