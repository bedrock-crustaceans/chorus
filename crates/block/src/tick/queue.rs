#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TickQueue {
    #[default]
    Scheduled,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueuedTick {
    pub queue: TickQueue,
    pub delay: u64,
}

impl QueuedTick {
    pub const fn scheduled(delay: u64) -> Self {
        Self { queue: TickQueue::Scheduled, delay }
    }

    pub const fn random(delay: u64) -> Self {
        Self { queue: TickQueue::Random, delay }
    }
}
