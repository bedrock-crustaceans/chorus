use bevy_ecs::prelude::Component;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eating {
    slot: u8,
    item: i16,
    remaining: u32,
}

impl Eating {
    pub fn start(slot: u8, item: i16) -> Self {
        Self { slot, item, remaining: EAT_TICKS }
    }

    pub fn is_holding(&self, slot: u8, item: i16) -> bool {
        self.slot == slot && self.item == item
    }

    pub fn tick(&mut self) -> bool {
        self.remaining = self.remaining.saturating_sub(1);
        self.remaining == 0
    }
}

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Eater(pub Option<Eating>);

pub const EAT_TICKS: u32 = 32;
