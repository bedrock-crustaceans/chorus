use bevy_ecs::prelude::Component;

#[derive(Component)]
pub struct EntityMonster {
    // NBT fields
    pub spawned_by_night: bool,
}
