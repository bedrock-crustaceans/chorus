use bevy_ecs::prelude::{Component, SystemSet};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovementAbilities {
    pub can_glide: bool,
    pub walks_on_powder_snow: bool,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MovementAbilitySystems;
