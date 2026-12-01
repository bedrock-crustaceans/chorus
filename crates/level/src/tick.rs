use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub type ChunkPos = (i32, i32);

pub trait TickGate {
    fn is_loaded(&self, pos: IVec3) -> bool;

    fn can_tick(&self, pos: IVec3) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingTick {
    pub pos: IVec3,
    pub delay: u64,
    pub block: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledTick {
    pub pos: IVec3,
    pub due: u64,
    pub priority: i8,
    pub block: Option<i32>,
    sequence: u64,
}

pub fn chunk_of(pos: IVec3) -> ChunkPos {
    (pos.x >> 4, pos.z >> 4)
}

#[derive(Default)]
pub struct TickArea {
    chunks: Option<FxHashSet<ChunkPos>>,
    centres: Vec<ChunkPos>,
    distance: i32,
}

impl TickArea {
    pub fn set(&mut self, centres: &[ChunkPos], distance: i32) {
        let distance = distance.max(0);
        let mut sorted = centres.to_vec();
        sorted.sort_unstable();
        if self.chunks.is_some() && self.distance == distance && self.centres == sorted {
            return;
        }
        self.centres = sorted;
        self.distance = distance;
        let mut chunks = FxHashSet::default();
        if distance > 0 {
            chunks.reserve(centres.len() * ((2 * distance + 1) * (2 * distance + 1)) as usize);
            for &(cx, cz) in centres {
                for dx in -distance..=distance {
                    for dz in -distance..=distance {
                        chunks.insert((cx + dx, cz + dz));
                    }
                }
            }
        }
        self.chunks = Some(chunks);
    }

    pub fn contains(&self, chunk: ChunkPos) -> bool {
        self.chunks.as_ref().is_none_or(|chunks| chunks.contains(&chunk))
    }

    pub fn chunks(&self) -> Option<impl Iterator<Item = ChunkPos> + '_> {
        self.chunks.as_ref().map(|chunks| chunks.iter().copied())
    }
}

#[derive(Clone, Copy)]
struct Slot {
    sequence: u64,
    due: u64,
    block: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    due: u64,
    priority: i8,
    x: i32,
    y: i32,
    z: i32,
    sequence: u64,
    block: Option<i32>,
}

impl Entry {
    fn pos(self) -> IVec3 {
        IVec3::new(self.x, self.y, self.z)
    }

    fn tick(self) -> ScheduledTick {
        ScheduledTick {
            pos: self.pos(),
            due: self.due,
            priority: self.priority,
            block: self.block,
            sequence: self.sequence,
        }
    }
}

fn order(tick: &ScheduledTick) -> (i8, i32, i32, i32) {
    (tick.priority, tick.pos.x, tick.pos.y, tick.pos.z)
}

#[derive(Default)]
pub struct TickScheduler {
    now: u64,
    sequence: u64,
    queue: BinaryHeap<Reverse<Entry>>,
    scheduled: FxHashMap<ChunkPos, FxHashMap<IVec3, Slot>>,
    count: usize,
    parked: FxHashMap<ChunkPos, Vec<ScheduledTick>>,
    due: Vec<ScheduledTick>,
    changed: FxHashSet<ChunkPos>,
}

impl TickScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.scheduled.clear();
        self.count = 0;
        self.parked.clear();
        self.due.clear();
        self.changed.clear();
    }

    pub fn is_scheduled(&self, pos: IVec3) -> bool {
        self.scheduled.get(&chunk_of(pos)).is_some_and(|slots| slots.contains_key(&pos))
    }

    pub fn schedule(&mut self, pos: IVec3, delay: u64) -> bool {
        self.schedule_with_priority(pos, delay, 0)
    }

    pub fn schedule_with_priority(&mut self, pos: IVec3, delay: u64, priority: i8) -> bool {
        self.schedule_block(pos, delay, priority, None, |_| false)
    }

    pub fn schedule_block(&mut self, pos: IVec3, delay: u64, priority: i8, block: Option<i32>, supersedes: impl FnOnce(Option<i32>) -> bool) -> bool {
        let scheduled = self.insert(pos, delay, priority, block, supersedes);
        if scheduled {
            self.changed.insert(chunk_of(pos));
        }
        scheduled
    }

    fn insert(&mut self, pos: IVec3, delay: u64, priority: i8, block: Option<i32>, supersedes: impl FnOnce(Option<i32>) -> bool) -> bool {
        let slots = self.scheduled.entry(chunk_of(pos)).or_default();
        match slots.get(&pos) {
            Some(slot) if !supersedes(slot.block) => return false,
            Some(_) => {}
            None => self.count += 1,
        }
        self.sequence += 1;
        let due = self.now.saturating_add(delay);
        slots.insert(pos, Slot { sequence: self.sequence, due, block });
        self.queue.push(Reverse(Entry {
            due,
            priority,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            sequence: self.sequence,
            block,
        }));
        true
    }

    pub fn scheduled_block(&self, pos: IVec3) -> Option<Option<i32>> {
        self.scheduled.get(&chunk_of(pos))?.get(&pos).map(|slot| slot.block)
    }

    pub fn attach(&mut self, ticks: impl IntoIterator<Item = PendingTick>) {
        for tick in ticks {
            self.insert(tick.pos, tick.delay, 0, tick.block, |_| false);
        }
    }

    pub fn snapshot_chunk(&self, chunk: ChunkPos) -> Vec<PendingTick> {
        let remaining = |due: u64| due.saturating_sub(self.now);
        let mut ticks: Vec<PendingTick> = Vec::new();
        if let Some(slots) = self.scheduled.get(&chunk) {
            ticks.extend(slots.iter().map(|(&pos, slot)| PendingTick {
                pos,
                delay: remaining(slot.due),
                block: slot.block,
            }));
        }
        ticks.sort_unstable_by_key(|tick| (tick.pos.x, tick.pos.y, tick.pos.z, tick.delay));
        ticks
    }

    pub fn retain_in_chunk(&mut self, chunk: ChunkPos, mut keep: impl FnMut(IVec3) -> bool) {
        let Some(slots) = self.scheduled.get_mut(&chunk) else { return };
        let before = slots.len();
        slots.retain(|&pos, _| keep(pos));
        if slots.len() != before {
            self.changed.insert(chunk);
        }
        self.count -= before - slots.len();
        if slots.is_empty() {
            self.scheduled.remove(&chunk);
        }
        if self.queue.len() > self.count * 2 + 1024 {
            self.compact();
        }
    }

    pub fn drop_chunk(&mut self, chunk: ChunkPos) {
        if let Some(slots) = self.scheduled.remove(&chunk) {
            self.count -= slots.len();
        }
        self.parked.remove(&chunk);
        self.changed.remove(&chunk);
        if self.queue.len() > self.count * 2 + 1024 {
            self.compact();
        }
    }

    fn compact(&mut self) {
        let scheduled = &self.scheduled;
        self.queue.retain(|entry| {
            scheduled
                .get(&chunk_of(entry.0.pos()))
                .and_then(|slots| slots.get(&entry.0.pos()))
                .is_some_and(|slot| slot.sequence == entry.0.sequence)
        });
    }

    fn take_slot(&mut self, pos: IVec3) {
        let chunk = chunk_of(pos);
        if let Some(slots) = self.scheduled.get_mut(&chunk) {
            if slots.remove(&pos).is_some() {
                self.count -= 1;
                self.changed.insert(chunk);
            }
            if slots.is_empty() {
                self.scheduled.remove(&chunk);
            }
        }
    }

    fn is_current(&self, entry: &Entry) -> bool {
        self.scheduled
            .get(&chunk_of(entry.pos()))
            .and_then(|slots| slots.get(&entry.pos()))
            .is_some_and(|slot| slot.sequence == entry.sequence)
    }

    pub fn advance<G: TickGate>(&mut self, grid: &G) {
        self.now += 1;
        self.due.clear();
        self.release_parked(grid);
        while let Some(&Reverse(entry)) = self.queue.peek() {
            if entry.due > self.now {
                break;
            }
            self.queue.pop();
            if !self.is_current(&entry) {
                continue;
            }
            let tick = entry.tick();
            if grid.can_tick(tick.pos) {
                self.take_slot(tick.pos);
                self.due.push(tick);
            } else if grid.is_loaded(tick.pos) {
                self.parked.entry(chunk_of(tick.pos)).or_default().push(tick);
            } else {
                self.take_slot(tick.pos);
            }
        }
        self.due.sort_unstable_by_key(order);
    }

    fn release_parked<G: TickGate>(&mut self, grid: &G) {
        if self.parked.is_empty() {
            return;
        }
        let Self {
            parked,
            scheduled,
            count,
            due,
            changed,
            ..
        } = self;
        parked.retain(|chunk, ticks| {
            let Some(first) = ticks.first() else { return false };
            if grid.can_tick(first.pos) {
                if let Some(slots) = scheduled.get_mut(chunk) {
                    for tick in ticks.iter() {
                        if slots.get(&tick.pos).is_some_and(|slot| slot.sequence == tick.sequence) {
                            slots.remove(&tick.pos);
                            *count -= 1;
                            changed.insert(*chunk);
                            due.push(*tick);
                        }
                    }
                    if slots.is_empty() {
                        scheduled.remove(chunk);
                    }
                }
                return false;
            }
            if grid.is_loaded(first.pos) {
                return true;
            }
            if let Some(slots) = scheduled.remove(chunk) {
                *count -= slots.len();
            }
            false
        });
    }

    pub fn take_changed(&mut self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.changed.drain()
    }

    pub fn due_len(&self) -> usize {
        self.due.len()
    }

    pub fn due_at(&self, index: usize) -> Option<ScheduledTick> {
        self.due.get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[derive(Default)]
    struct Loaded {
        chunks: HashSet<ChunkPos>,
        ticking: HashSet<ChunkPos>,
    }

    impl Loaded {
        fn with(chunks: &[ChunkPos]) -> Self {
            Self {
                chunks: chunks.iter().copied().collect(),
                ticking: chunks.iter().copied().collect(),
            }
        }
    }

    impl TickGate for Loaded {
        fn can_tick(&self, pos: IVec3) -> bool {
            self.ticking.contains(&chunk_of(pos))
        }

        fn is_loaded(&self, pos: IVec3) -> bool {
            self.chunks.contains(&chunk_of(pos))
        }
    }

    const HERE: IVec3 = IVec3::new(5, 10, 5);

    fn due_positions(ticks: &TickScheduler) -> Vec<IVec3> {
        (0..ticks.due_len()).filter_map(|index| ticks.due_at(index)).map(|tick| tick.pos).collect()
    }

    #[test]
    fn scheduling_and_running_change_a_chunk_but_attaching_loaded_ticks_does_not() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        let changed = |ticks: &mut TickScheduler| ticks.take_changed().collect::<Vec<_>>();

        ticks.attach([PendingTick { pos: HERE, delay: 1, block: None }]);
        assert!(changed(&mut ticks).is_empty());

        ticks.advance(&grid);
        assert_eq!(changed(&mut ticks), [(0, 0)]);

        ticks.schedule(IVec3::new(20, 10, 5), 1);
        assert_eq!(changed(&mut ticks), [(1, 0)]);
        assert!(!ticks.schedule(IVec3::new(20, 10, 5), 1));
        assert!(changed(&mut ticks).is_empty());
    }

    #[test]
    fn a_tick_is_due_after_its_delay() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 3);
        for _ in 0..2 {
            ticks.advance(&grid);
            assert!(due_positions(&ticks).is_empty());
        }
        ticks.advance(&grid);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn a_position_is_scheduled_once() {
        let mut ticks = TickScheduler::new();
        assert!(ticks.schedule(HERE, 5));
        assert!(!ticks.schedule(HERE, 1));
        assert!(ticks.schedule(HERE + IVec3::X, 5));
        assert_eq!(ticks.len(), 2);
        assert!(ticks.is_scheduled(HERE));
        assert!(!ticks.is_scheduled(HERE + IVec3::Y));
    }

    #[test]
    fn a_due_tick_can_be_scheduled_again() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid);
        assert_eq!(ticks.due_len(), 1);
        assert!(ticks.schedule(HERE, 1));
    }

    #[test]
    fn due_ticks_run_by_priority_then_position() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(IVec3::new(9, 0, 0), 1);
        ticks.schedule(IVec3::new(2, 0, 0), 1);
        ticks.schedule_with_priority(IVec3::new(15, 0, 0), 1, -1);
        ticks.advance(&grid);
        let xs: Vec<i32> = due_positions(&ticks).iter().map(|pos| pos.x).collect();
        assert_eq!(xs, vec![15, 2, 9]);
    }

    #[test]
    fn due_ticks_wait_in_a_loaded_chunk_that_cannot_tick_yet() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        for _ in 0..4 {
            ticks.advance(&grid);
            assert_eq!(ticks.due_len(), 0);
        }
        assert_eq!(ticks.len(), 1);
        assert!(!ticks.schedule(HERE, 1));
        grid.ticking.insert((0, 0));
        ticks.advance(&grid);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn due_ticks_of_an_unloaded_chunk_are_dropped() {
        let grid = Loaded::default();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid);
        assert_eq!(ticks.due_len(), 0);
        assert!(ticks.is_empty());
    }

    #[test]
    fn parked_ticks_are_dropped_when_their_chunk_unloads() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid);
        assert_eq!(ticks.len(), 1);
        grid.chunks.clear();
        ticks.advance(&grid);
        assert!(ticks.is_empty());
    }

    #[test]
    fn dropping_a_chunk_forgets_its_ticks_and_lets_them_be_attached_again() {
        let grid = Loaded::with(&[(0, 0), (1, 0)]);
        let mut ticks = TickScheduler::new();
        let other = IVec3::new(20, 0, 0);
        ticks.schedule(HERE, 2);
        ticks.schedule(other, 2);
        ticks.drop_chunk((0, 0));
        assert_eq!(ticks.len(), 1);
        ticks.attach([PendingTick { pos: HERE, delay: 1, block: None }]);
        ticks.advance(&grid);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        ticks.advance(&grid);
        assert_eq!(due_positions(&ticks), vec![other]);
    }

    #[test]
    fn a_superseded_tick_parked_in_a_waiting_chunk_does_not_fire() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule_block(HERE, 1, 0, Some(1), |_| false);
        ticks.advance(&grid);
        assert!(ticks.schedule_block(HERE, 1, 0, Some(2), |old| old == Some(1)));
        assert_eq!(ticks.len(), 1);
        ticks.advance(&grid);
        grid.ticking.insert((0, 0));
        ticks.advance(&grid);
        let blocks: Vec<Option<i32>> = (0..ticks.due_len()).filter_map(|index| ticks.due_at(index)).map(|tick| tick.block).collect();
        assert_eq!(blocks, vec![Some(2)]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn a_snapshot_lists_the_chunk_with_the_remaining_delays() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        let other = IVec3::new(6, 10, 5);
        ticks.schedule(HERE, 10);
        ticks.schedule(other, 30);
        ticks.schedule(IVec3::new(40, 0, 0), 3);
        ticks.advance(&grid);
        ticks.advance(&grid);
        assert_eq!(
            ticks.snapshot_chunk((0, 0)),
            vec![PendingTick { pos: HERE, delay: 8, block: None }, PendingTick { pos: other, delay: 28, block: None }]
        );
        assert!(ticks.snapshot_chunk((5, 5)).is_empty());
    }

    #[test]
    fn the_tick_area_gates_by_chunk_and_is_open_until_set() {
        let mut area = TickArea::default();
        assert!(area.contains((100, 100)));
        area.set(&[(0, 0)], 1);
        assert!(area.contains((1, -1)));
        assert!(!area.contains((2, 0)));
        assert_eq!(area.chunks().unwrap().count(), 9);
        area.set(&[(0, 0)], 0);
        assert!(!area.contains((0, 0)));
    }
}
