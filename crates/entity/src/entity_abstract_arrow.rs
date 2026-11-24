use bevy_ecs::prelude::Component;

#[derive(Component)]
pub struct EntityAbstractArrow {
    pub is_creative: bool,
    pub owner_id: i64,
    pub player: bool,
}
