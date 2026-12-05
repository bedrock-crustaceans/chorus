use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShieldFlags {
    pub blocking: bool,
    pub transition: bool,
    pub blocked: bool,
    pub damaged: bool,
}

#[derive(Message, Clone, Debug)]
pub struct ItemCooldownStarted {
    pub entity: Entity,
    pub category: String,
    pub ticks: u32,
}
