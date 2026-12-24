use bevy_ecs::prelude::{Entity, Message};

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Debug)]
pub enum SessionState {
    Negotiating,
    Resource,
    Setup,
    Play,
}

#[derive(Message, Clone, Debug)]
pub struct SessionStateChanged {
    pub entity: Entity,
    pub from: SessionState,
    pub to: SessionState,
}
