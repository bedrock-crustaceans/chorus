use crate::movement::MovementInput;
use std::collections::VecDeque;

const TICK_RESET_THRESHOLD: u64 = 100;

#[derive(Debug)]
pub struct InputQueue {
    inputs: VecDeque<MovementInput>,
    last_tick: Option<u64>,
    credit: u32,
    capacity: usize,
    max_burst: u32,
}

impl InputQueue {
    pub fn new(capacity: usize, max_burst: u32) -> Self {
        Self {
            inputs: VecDeque::new(),
            last_tick: None,
            credit: 0,
            capacity,
            max_burst,
        }
    }

    pub fn push(&mut self, input: MovementInput) -> bool {
        if let Some(last) = self.last_tick
            && input.tick <= last
        {
            if last - input.tick <= TICK_RESET_THRESHOLD {
                return false;
            }
            self.inputs.clear();
        }
        self.last_tick = Some(input.tick);
        if self.inputs.len() == self.capacity {
            self.inputs.pop_front();
        }
        self.inputs.push_back(input);
        true
    }

    pub fn take_due(&mut self) -> Vec<MovementInput> {
        self.credit = (self.credit + 1).min(self.max_burst.max(1));
        let count = (self.credit as usize).min(self.inputs.len());
        self.credit -= count as u32;
        self.inputs.drain(..count).collect()
    }

    pub fn clear(&mut self) {
        self.inputs.clear();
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
    fn a_client_tick_reset_is_accepted() {
        let mut queue = InputQueue::new(40, 10);
        queue.push(input(5000));
        queue.take_due();
        assert!(queue.push(input(3)));
        assert_eq!(ticks(&queue.take_due()), vec![3]);
    }
}
