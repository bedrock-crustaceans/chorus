use bevy_ecs::prelude::Component;

#[derive(Component, Default)]
pub struct Breedable {
    pub in_love: i32,
    pub love_cause: i64,
    pub breed_cooldown: i32,
}
