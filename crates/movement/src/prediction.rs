use crate::simulator::MovementSimulator;
use crate::state::{MovementInput, MovementState};
use crate::world::CollisionWorld;
use std::collections::VecDeque;

struct Entry {
    tick: u64,
    input: MovementInput,
}

pub struct PredictionHistory {
    entries: VecDeque<Entry>,
    capacity: usize,
}

impl PredictionHistory {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn record(&mut self, tick: u64, input: MovementInput) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry { tick, input });
    }

    pub fn step(&mut self, simulator: &dyn MovementSimulator, state: &mut MovementState, input: MovementInput, world: &dyn CollisionWorld) {
        self.record(input.tick, input);
        simulator.step(state, &input, world);
    }

    pub fn reconcile(&mut self, tick: u64, corrected: MovementState, simulator: &dyn MovementSimulator, world: &dyn CollisionWorld) -> Option<MovementState> {
        let index = self.entries.iter().position(|entry| entry.tick == tick)?;
        self.entries.drain(..=index);
        let mut state = corrected;
        for entry in &self.entries {
            simulator.step(&mut state, &entry.input, world);
        }
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::ParametricSimulator;
    use glam::{IVec3, Vec2, Vec3};

    struct Floor;

    impl CollisionWorld for Floor {
        fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
            (block.y < 0).then(|| (block.as_vec3(), block.as_vec3() + Vec3::ONE))
        }

        fn properties(&self, _block: IVec3) -> crate::world::BlockProperties {
            crate::world::BlockProperties::with_friction(0.6)
        }
    }

    fn walk(tick: u64) -> MovementInput {
        MovementInput {
            move_vector: Vec2::new(0.0, 1.0),
            tick,
            ..MovementInput::default()
        }
    }

    fn start() -> MovementState {
        MovementState {
            position: Vec3::new(0.5, 0.0, 0.5),
            on_ground: true,
            ..MovementState::default()
        }
    }

    #[test]
    fn replaying_an_accurate_correction_changes_nothing() {
        let simulator = ParametricSimulator::vanilla();
        let mut history = PredictionHistory::new(40);
        let mut state = start();
        let mut after_third = None;
        for tick in 1..=10 {
            history.step(&simulator, &mut state, walk(tick), &Floor);
            if tick == 3 {
                after_third = Some(state.clone());
            }
        }
        let replayed = history.reconcile(3, after_third.unwrap(), &simulator, &Floor).unwrap();
        assert!((replayed.position - state.position).length() < 1e-5);
        assert_eq!(history.len(), 7);
    }

    #[test]
    fn a_correction_shifts_every_later_tick() {
        let simulator = ParametricSimulator::vanilla();
        let mut history = PredictionHistory::new(40);
        let mut state = start();
        let mut after_third = None;
        for tick in 1..=10 {
            history.step(&simulator, &mut state, walk(tick), &Floor);
            if tick == 3 {
                after_third = Some(state.clone());
            }
        }
        let mut corrected = after_third.unwrap();
        corrected.position.x += 1.0;
        let replayed = history.reconcile(3, corrected, &simulator, &Floor).unwrap();
        assert!((replayed.position.x - state.position.x - 1.0).abs() < 1e-4);
    }

    #[test]
    fn an_unknown_tick_is_ignored() {
        let simulator = ParametricSimulator::vanilla();
        let mut history = PredictionHistory::new(4);
        let mut state = start();
        for tick in 1..=10 {
            history.step(&simulator, &mut state, walk(tick), &Floor);
        }
        assert_eq!(history.len(), 4);
        assert!(history.reconcile(2, start(), &simulator, &Floor).is_none());
    }
}
