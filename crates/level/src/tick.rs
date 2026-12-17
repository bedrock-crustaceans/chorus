use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;
use std::num::NonZeroUsize;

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

impl ScheduledTick {
    fn key(&self) -> (u64, i8, u64) {
        (self.due, self.priority, self.sequence)
    }
}

impl Ord for ScheduledTick {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for ScheduledTick {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

pub fn chunk_of(pos: IVec3) -> ChunkPos {
    (pos.x >> 4, pos.z >> 4)
}

pub const SHUFFLE_INTERVAL: u64 = 20;

fn shuffle(items: &mut [ChunkPos], seed: u64) {
    let mut state = seed;
    for index in 1..items.len() {
        let swap = chorus_block::tick::random_below(&mut state, index as u32 + 1);
        items.swap(index, swap as usize);
    }
}

fn square(distance: i32) -> Vec<ChunkPos> {
    (-distance..=distance).flat_map(|dx| (-distance..=distance).map(move |dz| (dx, dz))).collect()
}

#[derive(Default)]
pub struct TickArea {
    chunks: Option<FxHashSet<ChunkPos>>,
    centres: Vec<ChunkPos>,
    distance: i32,
    offsets: Vec<ChunkPos>,
    seed: u64,
}

impl TickArea {
    pub fn set(&mut self, centres: &[ChunkPos], distance: i32) {
        let distance = distance.max(0);
        let mut sorted = centres.to_vec();
        sorted.sort_unstable();
        if self.chunks.is_some() && self.distance == distance && self.centres == sorted {
            return;
        }
        if self.chunks.is_none() || self.distance != distance {
            self.offsets = square(distance);
            shuffle(&mut self.offsets, self.seed);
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

    pub fn reshuffle(&mut self, random: &mut u64) {
        self.seed = chorus_block::tick::splitmix64(random);
        self.offsets = square(self.distance);
        shuffle(&mut self.offsets, self.seed);
    }

    pub fn order(&self, loaded: impl Iterator<Item = ChunkPos>, tickable: impl Fn(ChunkPos) -> bool, out: &mut Vec<ChunkPos>) {
        out.clear();
        if self.chunks.is_none() {
            out.extend(loaded.filter(|&chunk| tickable(chunk)));
            out.sort_unstable();
            shuffle(out, self.seed);
            return;
        }
        let mut seen = FxHashSet::default();
        for &(cx, cz) in &self.centres {
            for &(dx, dz) in &self.offsets {
                let chunk = (cx + dx, cz + dz);
                if tickable(chunk) && seen.insert(chunk) {
                    out.push(chunk);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Slot {
    sequence: u64,
    due: u64,
    block: Option<i32>,
}

fn is_current(scheduled: &FxHashMap<ChunkPos, FxHashMap<IVec3, Slot>>, tick: &ScheduledTick) -> bool {
    scheduled
        .get(&chunk_of(tick.pos))
        .and_then(|slots| slots.get(&tick.pos))
        .is_some_and(|slot| slot.sequence == tick.sequence)
}

#[derive(Clone, Copy)]
enum Access {
    Ticking,
    Waiting,
    Unloaded,
}

struct Turn {
    access: Access,
    taken: usize,
}

impl Turn {
    fn new<G: TickGate>(grid: &G, pos: IVec3) -> Self {
        let access = if grid.can_tick(pos) {
            Access::Ticking
        } else if grid.is_loaded(pos) {
            Access::Waiting
        } else {
            Access::Unloaded
        };
        Self { access, taken: 0 }
    }
}

#[derive(Default)]
struct DueQueue {
    buckets: BTreeMap<u64, Vec<ScheduledTick>>,
}

impl DueQueue {
    fn push(&mut self, tick: ScheduledTick) {
        self.buckets.entry(tick.due).or_default().push(tick);
    }

    fn take_due(&mut self, now: u64, out: &mut Vec<ScheduledTick>) {
        while let Some(bucket) = self.buckets.first_entry().filter(|bucket| *bucket.key() <= now) {
            out.append(&mut bucket.remove());
        }
        out.sort_unstable();
    }

    fn len(&self) -> usize {
        self.buckets.values().map(Vec::len).sum()
    }

    fn retain(&mut self, mut keep: impl FnMut(&ScheduledTick) -> bool) {
        self.buckets.retain(|_, ticks| {
            ticks.retain(&mut keep);
            !ticks.is_empty()
        });
    }

    fn clear(&mut self) {
        self.buckets.clear();
    }
}

#[derive(Default)]
pub struct TickScheduler {
    now: u64,
    sequence: u64,
    queue: DueQueue,
    scheduled: FxHashMap<ChunkPos, FxHashMap<IVec3, Slot>>,
    count: usize,
    parked: FxHashMap<ChunkPos, Vec<ScheduledTick>>,
    due: Vec<ScheduledTick>,
    turns: FxHashMap<ChunkPos, Turn>,
    ready: Vec<ScheduledTick>,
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
        self.queue.push(ScheduledTick {
            pos,
            due,
            priority,
            block,
            sequence: self.sequence,
        });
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
        self.queue.retain(|tick| is_current(scheduled, tick));
    }

    pub fn advance<G: TickGate>(&mut self, grid: &G, per_chunk: NonZeroUsize) {
        self.now += 1;
        self.due.clear();
        self.requeue_parked(grid);
        self.queue.take_due(self.now, &mut self.ready);
        for tick in self.ready.drain(..) {
            let chunk = chunk_of(tick.pos);
            let Some(slots) = self.scheduled.get_mut(&chunk) else { continue };
            if slots.get(&tick.pos).is_none_or(|slot| slot.sequence != tick.sequence) {
                continue;
            }
            let turn = self.turns.entry(chunk).or_insert_with(|| Turn::new(grid, tick.pos));
            match turn.access {
                Access::Waiting => {
                    self.parked.entry(chunk).or_default().push(tick);
                    continue;
                }
                Access::Ticking if turn.taken >= per_chunk.get() => {
                    self.queue.push(tick);
                    continue;
                }
                Access::Ticking => {
                    turn.taken += 1;
                    self.due.push(tick);
                }
                Access::Unloaded => {}
            }
            slots.remove(&tick.pos);
            self.count -= 1;
            self.changed.insert(chunk);
            if slots.is_empty() {
                self.scheduled.remove(&chunk);
            }
        }
        self.turns.clear();
        self.due.sort_by_key(|tick| chunk_of(tick.pos));
    }

    fn requeue_parked<G: TickGate>(&mut self, grid: &G) {
        if self.parked.is_empty() {
            return;
        }
        let Self { parked, scheduled, count, queue, .. } = self;
        parked.retain(|chunk, ticks| {
            let Some(first) = ticks.first() else { return false };
            if grid.can_tick(first.pos) {
                ticks.drain(..).for_each(|tick| queue.push(tick));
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

    pub fn due_in(&self, chunk: ChunkPos) -> std::ops::Range<usize> {
        let start = self.due.partition_point(|tick| chunk_of(tick.pos) < chunk);
        let end = self.due.partition_point(|tick| chunk_of(tick.pos) <= chunk);
        start..end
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
    const PER_CHUNK: NonZeroUsize = NonZeroUsize::new(100).unwrap();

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

        ticks.advance(&grid, PER_CHUNK);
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
            ticks.advance(&grid, PER_CHUNK);
            assert!(due_positions(&ticks).is_empty());
        }
        ticks.advance(&grid, PER_CHUNK);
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
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(ticks.due_len(), 1);
        assert!(ticks.schedule(HERE, 1));
    }

    fn due_xs(ticks: &TickScheduler) -> Vec<i32> {
        due_positions(ticks).iter().map(|pos| pos.x).collect()
    }

    #[test]
    fn due_ticks_run_by_priority_then_scheduling_order() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(IVec3::new(9, 0, 0), 1);
        ticks.schedule(IVec3::new(2, 0, 0), 1);
        ticks.schedule_with_priority(IVec3::new(15, 0, 0), 1, -1);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_xs(&ticks), vec![15, 9, 2]);
    }

    #[test]
    fn leftovers_of_a_capped_chunk_run_before_newer_ticks_whatever_their_priority() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        let limit = NonZeroUsize::new(3).unwrap();
        let at = |x| IVec3::new(x, 0, 0);
        for x in [9, 2, 7, 4] {
            ticks.schedule(at(x), 1);
        }
        ticks.advance(&grid, limit);
        assert_eq!(due_xs(&ticks), vec![9, 2, 7]);
        ticks.schedule_with_priority(at(1), 1, -1);
        ticks.schedule(at(3), 1);
        ticks.schedule_with_priority(at(5), 1, -1);
        ticks.advance(&grid, limit);
        assert_eq!(due_xs(&ticks), vec![4, 1, 5]);
        ticks.advance(&grid, limit);
        assert_eq!(due_xs(&ticks), vec![3]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn due_ticks_wait_in_a_loaded_chunk_that_cannot_tick_yet() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        for _ in 0..4 {
            ticks.advance(&grid, PER_CHUNK);
            assert_eq!(ticks.due_len(), 0);
        }
        assert_eq!(ticks.len(), 1);
        assert!(!ticks.schedule(HERE, 1));
        grid.ticking.insert((0, 0));
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn due_ticks_of_an_unloaded_chunk_are_dropped() {
        let grid = Loaded::default();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(ticks.due_len(), 0);
        assert!(ticks.is_empty());
    }

    #[test]
    fn parked_ticks_are_dropped_when_their_chunk_unloads() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(ticks.len(), 1);
        grid.chunks.clear();
        ticks.advance(&grid, PER_CHUNK);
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
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![other]);
    }

    #[test]
    fn a_superseded_tick_parked_in_a_waiting_chunk_does_not_fire() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule_block(HERE, 1, 0, Some(1), |_| false);
        ticks.advance(&grid, PER_CHUNK);
        assert!(ticks.schedule_block(HERE, 1, 0, Some(2), |old| old == Some(1)));
        assert_eq!(ticks.len(), 1);
        ticks.advance(&grid, PER_CHUNK);
        grid.ticking.insert((0, 0));
        ticks.advance(&grid, PER_CHUNK);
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
        ticks.advance(&grid, PER_CHUNK);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(
            ticks.snapshot_chunk((0, 0)),
            vec![PendingTick { pos: HERE, delay: 8, block: None }, PendingTick { pos: other, delay: 28, block: None }]
        );
        assert!(ticks.snapshot_chunk((5, 5)).is_empty());
    }

    fn column(x: i32, heights: std::ops::Range<i32>) -> Vec<IVec3> {
        heights.map(|y| IVec3::new(x, y, 0)).collect()
    }

    #[test]
    fn a_chunk_runs_at_most_its_limit_and_the_oldest_leftovers_go_first() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        for pos in column(0, 0..150) {
            ticks.schedule(pos, 1);
        }
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), column(0, 0..100));
        for pos in column(0, 200..300) {
            ticks.schedule_with_priority(pos, 1, -1);
        }
        ticks.advance(&grid, PER_CHUNK);
        let mut ran = due_positions(&ticks);
        ran.sort_unstable_by_key(|pos| pos.y);
        assert_eq!(ran, [column(0, 100..150), column(0, 200..250)].concat());
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), column(0, 250..300));
        assert!(ticks.is_empty());
    }

    #[test]
    fn the_limit_counts_each_chunk_on_its_own() {
        let grid = Loaded::with(&[(0, 0), (1, 0)]);
        let mut ticks = TickScheduler::new();
        for pos in column(0, 0..150).into_iter().chain(column(16, 0..150)) {
            ticks.schedule(pos, 1);
        }
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), [column(0, 0..100), column(16, 0..100)].concat());
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), [column(0, 100..150), column(16, 100..150)].concat());
    }

    #[test]
    fn the_limit_is_the_one_given_and_also_holds_released_ticks_back() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        let limit = NonZeroUsize::new(3).unwrap();
        for pos in column(0, 0..5) {
            ticks.schedule(pos, 1);
        }
        ticks.advance(&grid, limit);
        assert_eq!(ticks.due_len(), 0);
        grid.ticking.insert((0, 0));
        ticks.advance(&grid, limit);
        assert_eq!(due_positions(&ticks), column(0, 0..3));
        ticks.advance(&grid, limit);
        assert_eq!(due_positions(&ticks), column(0, 3..5));
        assert!(ticks.is_empty());
    }

    #[test]
    fn the_tick_area_gates_by_chunk_and_is_open_until_set() {
        let mut area = TickArea::default();
        assert!(area.contains((100, 100)));
        area.set(&[(0, 0)], 1);
        assert!(area.contains((1, -1)));
        assert!(!area.contains((2, 0)));
        let mut order = Vec::new();
        area.order(std::iter::empty(), |chunk| area.contains(chunk), &mut order);
        assert_eq!(order.len(), 9);
        area.set(&[(0, 0)], 0);
        assert!(!area.contains((0, 0)));
    }

    fn ordered(area: &TickArea, loaded: &[ChunkPos]) -> Vec<ChunkPos> {
        let mut order = Vec::new();
        area.order(loaded.iter().copied(), |chunk| area.contains(chunk), &mut order);
        order
    }

    #[test]
    fn each_centre_visits_its_shuffled_offsets_once_and_shared_chunks_go_to_the_first_centre() {
        let mut area = TickArea::default();
        area.set(&[(0, 0), (1, 0)], 1);
        area.reshuffle(&mut 7);
        let order = ordered(&area, &[]);
        assert_eq!(order.len(), 12);
        assert_eq!(order.iter().copied().collect::<FxHashSet<_>>().len(), 12);
        assert!(order[..9].iter().all(|&(x, z)| x.abs() <= 1 && z.abs() <= 1));
        assert!(order[9..].iter().all(|&(x, _)| x == 2));
        let positions: Vec<ChunkPos> = (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))).collect();
        assert_ne!(order[..9], positions[..], "the offsets are shuffled");
    }

    #[test]
    fn the_order_holds_until_the_next_reshuffle_and_follows_the_seed() {
        let loaded: Vec<ChunkPos> = (0..6).flat_map(|x| (0..6).map(move |z| (x, z))).collect();
        let mut random = 3;
        let mut area = TickArea::default();
        area.reshuffle(&mut random);
        let first = ordered(&area, &loaded);
        assert_eq!(ordered(&area, &loaded), first);
        area.reshuffle(&mut random);
        let second = ordered(&area, &loaded);
        assert_ne!(second, first);
        let mut sorted = second.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, loaded);
        let mut replay = TickArea::default();
        let mut random = 3;
        replay.reshuffle(&mut random);
        assert_eq!(ordered(&replay, &loaded), first);
    }
}
