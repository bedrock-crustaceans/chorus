use super::message::InputDropReason;
use crate::movement::MovementInput;
use std::collections::VecDeque;

const TICK_RESET_THRESHOLD: u64 = 100;
const TOLERATED_BACKLOG: usize = 4;
const BACKLOG_GRACE_TICKS: u32 = 20;

#[derive(Debug)]
pub struct InputQueue {
    inputs: VecDeque<MovementInput>,
    last_tick: Option<u64>,
    credit: u32,
    capacity: usize,
    max_burst: u32,
    behind_ticks: u32,
    idle_ticks: u32,
    dropped: Vec<InputDropReason>,
}

impl InputQueue {
    pub fn new(capacity: usize, max_burst: u32) -> Self {
        Self {
            inputs: VecDeque::new(),
            last_tick: None,
            credit: 0,
            capacity,
            max_burst,
            behind_ticks: 0,
            idle_ticks: 0,
            dropped: Vec::new(),
        }
    }

    pub fn push(&mut self, input: MovementInput) -> bool {
        if let Some(last) = self.last_tick
            && input.tick <= last
        {
            if last - input.tick <= TICK_RESET_THRESHOLD {
                self.dropped.push(InputDropReason::Stale);
                return false;
            }
            self.dropped.push(InputDropReason::TickReset);
            self.inputs.clear();
        }
        self.last_tick = Some(input.tick);
        if self.inputs.len() == self.capacity {
            self.inputs.pop_front();
            self.dropped.push(InputDropReason::Overflow);
        }
        self.inputs.push_back(input);
        true
    }

    pub fn take_due(&mut self) -> Vec<MovementInput> {
        self.credit = (self.credit + 1).min(self.max_burst.max(1));
        let count = (self.credit as usize).min(self.inputs.len());
        self.credit -= count as u32;
        let due = self.inputs.drain(..count).collect();
        self.idle_ticks = if count == 0 { self.idle_ticks.saturating_add(1) } else { 0 };
        self.behind_ticks = if self.inputs.len() > TOLERATED_BACKLOG { self.behind_ticks + 1 } else { 0 };
        if self.behind_ticks > BACKLOG_GRACE_TICKS {
            self.dropped.extend(self.inputs.drain(..).map(|_| InputDropReason::Overflow));
            self.behind_ticks = 0;
        }
        due
    }

    pub fn idle_ticks(&self) -> u32 {
        self.idle_ticks
    }

    pub fn spend_idle_tick(&mut self) {
        self.credit = self.credit.saturating_sub(1);
    }

    pub fn note_dropped(&mut self, reason: InputDropReason) {
        self.dropped.push(reason);
    }

    pub fn drain_dropped(&mut self) -> impl Iterator<Item = InputDropReason> + '_ {
        self.dropped.drain(..)
    }

    pub fn clear(&mut self) {
        self.inputs.clear();
        self.behind_ticks = 0;
        self.idle_ticks = 0;
    }

    pub fn len(&self) -> usize {
        self.inputs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(tick: u64) -> MovementInput {
        MovementInput { tick, ..MovementInput::default() }
    }

    fn ticks(inputs: &[MovementInput]) -> Vec<u64> {
        inputs.iter().map(|input| input.tick).collect()
    }

    #[test]
    fn one_input_per_tick_is_simulated_once_in_order() {
        let mut queue = InputQueue::new(40, 10);
        for tick in 1..=3 {
            assert!(queue.push(input(tick)));
            assert_eq!(ticks(&queue.take_due()), vec![tick]);
        }
    }

    #[test]
    fn a_tick_without_input_simulates_nothing() {
        let mut queue = InputQueue::new(40, 10);
        queue.push(input(1));
        assert_eq!(ticks(&queue.take_due()), vec![1]);
        assert!(queue.take_due().is_empty());
        assert!(queue.take_due().is_empty());
    }

    #[test]
    fn a_burst_after_a_stall_is_caught_up_in_order() {
        let mut queue = InputQueue::new(40, 10);
        queue.push(input(1));
        assert_eq!(ticks(&queue.take_due()), vec![1]);
        assert!(queue.take_due().is_empty());
        assert!(queue.take_due().is_empty());
        for tick in 2..=4 {
            queue.push(input(tick));
        }
        assert_eq!(ticks(&queue.take_due()), vec![2, 3, 4]);
    }

    #[test]
    fn duplicates_and_out_of_order_inputs_are_dropped() {
        let mut queue = InputQueue::new(40, 10);
        assert!(queue.push(input(5)));
        assert!(!queue.push(input(5)));
        assert!(!queue.push(input(4)));
        assert!(queue.push(input(6)));
        assert_eq!(ticks(&queue.take_due()), vec![5]);
        assert_eq!(ticks(&queue.take_due()), vec![6]);
    }

    #[test]
    fn flooding_cannot_move_faster_than_the_burst_allowance() {
        let mut queue = InputQueue::new(1000, 3);
        for tick in 1..=50 {
            queue.push(input(tick));
        }
        let first = queue.take_due();
        assert_eq!(first.len(), 1);
        let mut processed = first.len();
        for _ in 0..9 {
            processed += queue.take_due().len();
        }
        assert_eq!(processed, 10);
        assert_eq!(queue.len(), 40);
    }

    #[test]
    fn the_queue_drops_the_oldest_inputs_when_full() {
        let mut queue = InputQueue::new(3, 10);
        for tick in 1..=5 {
            queue.push(input(tick));
        }
        assert_eq!(queue.len(), 3);
        assert_eq!(ticks(&queue.take_due()), vec![3]);
        assert_eq!(ticks(&queue.take_due()), vec![4]);
        assert_eq!(ticks(&queue.take_due()), vec![5]);
    }

    #[test]
    fn a_lasting_backlog_is_dropped_so_the_server_catches_up() {
        let mut queue = InputQueue::new(40, 10);
        for tick in 1..=40 {
            queue.push(input(tick));
        }
        let mut simulated = 0;
        for tick in 41..=80 {
            queue.push(input(tick));
            simulated += queue.take_due().len();
        }
        assert!(queue.is_empty(), "{}", queue.len());
        assert!(simulated <= 40 + 10, "{simulated}");
        queue.push(input(81));
        assert_eq!(ticks(&queue.take_due()), vec![81]);
    }

    #[test]
    fn a_short_backlog_after_a_stall_drains_without_loss() {
        let mut queue = InputQueue::new(40, 10);
        for _ in 0..12 {
            queue.take_due();
        }
        for tick in 1..=12 {
            queue.push(input(tick));
        }
        let mut simulated = queue.take_due().len();
        for tick in 13..=60 {
            queue.push(input(tick));
            simulated += queue.take_due().len();
        }
        assert_eq!(simulated + queue.len(), 60);
        assert_eq!(queue.drain_dropped().count(), 0);
    }

    #[test]
    fn every_discarded_input_names_its_reason() {
        let mut queue = InputQueue::new(1, 10);
        queue.push(input(500));
        queue.push(input(500));
        queue.push(input(501));
        queue.push(input(3));
        assert_eq!(
            queue.drain_dropped().collect::<Vec<_>>(),
            vec![InputDropReason::Stale, InputDropReason::Overflow, InputDropReason::TickReset]
        );
    }

    #[test]
    fn steps_taken_while_idle_are_not_repeated_by_late_inputs() {
        let mut queue = InputQueue::new(40, 10);
        for _ in 0..30 {
            queue.take_due();
        }
        for _ in 0..50 {
            assert!(queue.take_due().is_empty());
            queue.spend_idle_tick();
        }
        for tick in 1..=40 {
            queue.push(input(tick));
        }
        assert_eq!(queue.take_due().len(), 10);
    }

    #[test]
    fn a_client_tick_reset_is_accepted() {
        let mut queue = InputQueue::new(40, 10);
        queue.push(input(5000));
        queue.take_due();
        assert!(queue.push(input(3)));
        assert_eq!(ticks(&queue.take_due()), vec![3]);
    }
}
