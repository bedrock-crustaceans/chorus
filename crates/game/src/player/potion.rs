use bevy_ecs::prelude::Component;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drinking {
    pub slot: u8,
    pub item: i16,
    pub remaining: u32,
}

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Drinker(pub Option<Drinking>);
