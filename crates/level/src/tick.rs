use chorus_block::tick::TickQueue;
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
    pub queue: TickQueue,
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

pub fn tick_offsets(distance: i32) -> Vec<ChunkPos> {
    let mut offsets = Vec::new();
    for row in 0..distance {
        for x in -(row + 1)..=row + 1 {
            offsets.push((x, distance - row));
            offsets.push((x, row - distance));
            if row == distance - 1 {
                offsets.push((x, 0));
            }
        }
    }
    offsets
}

pub type TickRegion = (ChunkPos, Vec<ChunkPos>);

#[derive(Default)]
pub struct TickArea {
    chunks: Option<FxHashSet<ChunkPos>>,
    regions: Vec<TickRegion>,
    orders: Vec<Vec<ChunkPos>>,
    seed: u64,
}

impl TickArea {
    pub fn set(&mut self, regions: &[TickRegion]) {
        let mut sorted = regions.to_vec();
        sorted.sort_unstable();
        if self.chunks.is_some() && self.regions == sorted {
            return;
        }
        self.chunks = Some(sorted.iter().flat_map(|((cx, cz), offsets)| offsets.iter().map(move |(dx, dz)| (cx + dx, cz + dz))).collect());
        self.regions = sorted;
        self.shuffle_orders();
    }

    fn shuffle_orders(&mut self) {
        let seed = self.seed;
        self.orders = self
            .regions
            .iter()
            .map(|(_, offsets)| {
                let mut order = offsets.clone();
                shuffle(&mut order, seed);
                order
            })
            .collect();
    }

    pub fn contains(&self, chunk: ChunkPos) -> bool {
        self.chunks.as_ref().is_none_or(|chunks| chunks.contains(&chunk))
    }

    pub fn reshuffle(&mut self, random: &mut u64) {
        self.seed = chorus_block::tick::splitmix64(random);
        self.shuffle_orders();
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
        for (&((cx, cz), _), order) in self.regions.iter().zip(&self.orders) {
            for &(dx, dz) in order {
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
    pos: IVec3,
    block: Option<i32>,
    due: u64,
}

type Slots = FxHashMap<u64, Slot>;

fn is_current(scheduled: &FxHashMap<ChunkPos, Slots>, tick: &ScheduledTick) -> bool {
    scheduled.get(&chunk_of(tick.pos)).is_some_and(|slots| slots.contains_key(&tick.sequence))
}

#[derive(Clone, Copy)]
enum Access {
    Active,
    Waiting,
    Unloaded,
}

impl Access {
    fn of<G: TickGate>(grid: &G, pos: IVec3) -> Self {
        if grid.can_tick(pos) {
            Self::Active
        } else if grid.is_loaded(pos) {
            Self::Waiting
        } else {
            Self::Unloaded
        }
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
struct ChunkClock {
    now: u64,
    queue: DueQueue,
}

#[derive(Default)]
pub struct TickScheduler {
    kind: TickQueue,
    step: u64,
    now: u64,
    sequence: u64,
    queue: DueQueue,
    scheduled: FxHashMap<ChunkPos, Slots>,
    count: usize,
    parked: FxHashMap<ChunkPos, Vec<ScheduledTick>>,
    due: Vec<ScheduledTick>,
    access: FxHashMap<ChunkPos, Access>,
    taken: Vec<ScheduledTick>,
    ready: FxHashMap<ChunkPos, Vec<ScheduledTick>>,
    processed: Option<FxHashSet<ChunkPos>>,
    changed: FxHashSet<ChunkPos>,
    clocks: FxHashMap<ChunkPos, ChunkClock>,
}

impl TickScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn for_queue(kind: TickQueue) -> Self {
        Self { kind, ..Self::default() }
    }

    pub fn kind(&self) -> TickQueue {
        self.kind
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
        self.ready.clear();
        self.changed.clear();
        self.clocks.clear();
    }

    fn slots_at(&self, pos: IVec3) -> impl Iterator<Item = &Slot> {
        self.scheduled.get(&chunk_of(pos)).into_iter().flat_map(|slots| slots.values()).filter(move |slot| slot.pos == pos)
    }

    pub fn is_scheduled(&self, pos: IVec3) -> bool {
        self.slots_at(pos).next().is_some()
    }

    pub fn is_scheduled_block(&self, pos: IVec3, block: Option<i32>) -> bool {
        self.slots_at(pos).any(|slot| slot.block == block)
    }

    pub fn is_scheduled_at(&self, pos: IVec3, delay: u64, matches: impl Fn(Option<i32>) -> bool) -> bool {
        let due = self.due_after(chunk_of(pos), delay);
        self.slots_at(pos).any(|slot| slot.due == due && matches(slot.block))
    }

    pub fn schedule(&mut self, pos: IVec3, delay: u64) {
        self.schedule_with_priority(pos, delay, 0);
    }

    pub fn schedule_with_priority(&mut self, pos: IVec3, delay: u64, priority: i8) {
        self.schedule_block(pos, delay, priority, None);
    }

    pub fn schedule_block(&mut self, pos: IVec3, delay: u64, priority: i8, block: Option<i32>) {
        self.insert(pos, delay, priority, block);
        self.changed.insert(chunk_of(pos));
    }

    fn waiting(&self, chunk: ChunkPos) -> bool {
        self.processed.as_ref().is_some_and(|processed| !processed.contains(&chunk))
    }

    fn due_after(&self, chunk: ChunkPos, delay: u64) -> u64 {
        let base = match self.kind {
            TickQueue::Random => self.clocks.get(&chunk).map_or(0, |clock| clock.now),
            TickQueue::Scheduled if self.waiting(chunk) => self.now - self.step,
            TickQueue::Scheduled => self.now,
        };
        base.saturating_add(delay)
    }

    fn insert(&mut self, pos: IVec3, delay: u64, priority: i8, block: Option<i32>) {
        let chunk = chunk_of(pos);
        let due = self.due_after(chunk, delay);
        let waiting = self.waiting(chunk);
        self.count += 1;
        self.sequence += 1;
        self.scheduled.entry(chunk).or_default().insert(self.sequence, Slot { pos, block, due });
        if self.kind == TickQueue::Random {
            self.clocks.entry(chunk).or_default().queue.push(ScheduledTick {
                pos,
                due,
                priority,
                block,
                sequence: self.sequence,
            });
            return;
        }
        let tick = ScheduledTick {
            pos,
            due,
            priority,
            block,
            sequence: self.sequence,
        };
        if waiting && due <= self.now {
            self.ready.entry(chunk).or_default().push(tick);
        } else {
            self.queue.push(tick);
        }
    }

    pub fn attach(&mut self, ticks: impl IntoIterator<Item = PendingTick>) {
        for tick in ticks {
            self.insert(tick.pos, tick.delay, 0, tick.block);
        }
    }

    pub fn snapshot_chunk(&self, chunk: ChunkPos) -> Vec<PendingTick> {
        let base = match self.kind {
            TickQueue::Scheduled => self.now,
            TickQueue::Random => self.clocks.get(&chunk).map_or(0, |clock| clock.now),
        };
        let remaining = |due: u64| due.saturating_sub(base);
        let mut ticks: Vec<PendingTick> = Vec::new();
        if let Some(slots) = self.scheduled.get(&chunk) {
            ticks.extend(slots.values().map(|slot| PendingTick {
                pos: slot.pos,
                delay: remaining(slot.due),
                block: slot.block,
                queue: self.kind,
            }));
        }
        ticks.sort_unstable_by_key(|tick| (tick.pos.x, tick.pos.y, tick.pos.z, tick.delay, tick.block));
        ticks
    }

    pub fn retain_in_chunk(&mut self, chunk: ChunkPos, mut keep: impl FnMut(IVec3, Option<i32>) -> bool) {
        let Some(slots) = self.scheduled.get_mut(&chunk) else { return };
        let before = slots.len();
        slots.retain(|_, slot| keep(slot.pos, slot.block));
        if slots.len() != before {
            self.changed.insert(chunk);
        }
        self.count -= before - slots.len();
        if slots.is_empty() {
            self.scheduled.remove(&chunk);
            self.clocks.remove(&chunk);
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
        self.ready.remove(&chunk);
        self.changed.remove(&chunk);
        self.clocks.remove(&chunk);
        if self.queue.len() > self.count * 2 + 1024 {
            self.compact();
        }
    }

    fn compact(&mut self) {
        let scheduled = &self.scheduled;
        self.queue.retain(|tick| is_current(scheduled, tick));
        for clock in self.clocks.values_mut() {
            clock.queue.retain(|tick| is_current(scheduled, tick));
        }
    }

    pub fn advance<G: TickGate>(&mut self, grid: &G, per_chunk: NonZeroUsize) {
        self.begin(grid);
        self.take_all(per_chunk);
    }

    pub fn take_all(&mut self, per_chunk: NonZeroUsize) {
        let mut chunks: Vec<ChunkPos> = self.ready.keys().chain(self.clocks.keys()).copied().collect();
        chunks.sort_unstable();
        chunks.dedup();
        for chunk in chunks {
            self.take(chunk, per_chunk);
        }
        self.end();
    }

    pub fn begin<G: TickGate>(&mut self, grid: &G) {
        self.begin_by(grid, 1);
    }

    pub fn begin_by<G: TickGate>(&mut self, grid: &G, step: u64) {
        self.end();
        self.due.clear();
        if self.kind == TickQueue::Random {
            self.step = step;
            self.drop_unloaded_clocks(grid);
            return;
        }
        if step == 0 {
            return;
        }
        self.step = step;
        self.now += step;
        self.requeue_parked(grid);
        self.queue.take_due(self.now, &mut self.taken);
        for tick in self.taken.drain(..) {
            let chunk = chunk_of(tick.pos);
            let Some(slots) = self.scheduled.get_mut(&chunk) else { continue };
            if !slots.contains_key(&tick.sequence) {
                continue;
            }
            match *self.access.entry(chunk).or_insert_with(|| Access::of(grid, tick.pos)) {
                Access::Active => self.ready.entry(chunk).or_default().push(tick),
                Access::Waiting => self.parked.entry(chunk).or_default().push(tick),
                Access::Unloaded => {
                    slots.remove(&tick.sequence);
                    self.count -= 1;
                    self.changed.insert(chunk);
                    if slots.is_empty() {
                        self.scheduled.remove(&chunk);
                    }
                }
            }
        }
        self.access.clear();
        self.processed = Some(FxHashSet::default());
    }

    pub fn take(&mut self, chunk: ChunkPos, per_chunk: NonZeroUsize) -> std::ops::Range<usize> {
        if let Some(processed) = self.processed.as_mut() {
            processed.insert(chunk);
        }
        let start = self.due.len();
        let mut ready = match self.kind {
            TickQueue::Scheduled => {
                let Some(ready) = self.ready.remove(&chunk) else { return start..start };
                ready
            }
            TickQueue::Random => {
                let Some(clock) = self.clocks.get_mut(&chunk) else { return start..start };
                clock.now += self.step;
                let mut ready = Vec::new();
                clock.queue.take_due(clock.now, &mut ready);
                ready
            }
        };
        ready.retain(|tick| is_current(&self.scheduled, tick));
        ready.sort_unstable();
        let leftovers = ready.split_off(ready.len().min(per_chunk.get()));
        match self.clocks.get_mut(&chunk) {
            Some(clock) => leftovers.into_iter().for_each(|tick| clock.queue.push(tick)),
            None => leftovers.into_iter().for_each(|tick| self.queue.push(tick)),
        }
        if !ready.is_empty()
            && let Some(slots) = self.scheduled.get_mut(&chunk)
        {
            for tick in &ready {
                slots.remove(&tick.sequence);
            }
            self.count -= ready.len();
            self.changed.insert(chunk);
            if slots.is_empty() {
                self.scheduled.remove(&chunk);
                self.clocks.remove(&chunk);
            }
        }
        self.due.append(&mut ready);
        start..self.due.len()
    }

    pub fn end(&mut self) {
        self.processed = None;
        let Self { ready, queue, .. } = self;
        for (_, ticks) in ready.drain() {
            ticks.into_iter().for_each(|tick| queue.push(tick));
        }
    }

    fn drop_unloaded_clocks<G: TickGate>(&mut self, grid: &G) {
        let Self {
            clocks, scheduled, count, changed, ..
        } = self;
        clocks.retain(|chunk, _| {
            let Some(slots) = scheduled.get(chunk) else { return false };
            let Some(slot) = slots.values().next() else { return false };
            if grid.is_loaded(slot.pos) {
                return true;
            }
            *count -= slots.len();
            scheduled.remove(chunk);
            changed.insert(*chunk);
            false
        });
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

        ticks.attach([PendingTick {
            pos: HERE,
            delay: 1,
            block: None,
            queue: TickQueue::Scheduled,
        }]);
        assert!(changed(&mut ticks).is_empty());

        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(changed(&mut ticks), [(0, 0)]);

        ticks.schedule(IVec3::new(20, 10, 5), 1);
        assert_eq!(changed(&mut ticks), [(1, 0)]);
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
    fn identical_ticks_are_all_kept_and_all_run() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.schedule(HERE, 1);
        ticks.schedule(HERE + IVec3::X, 5);
        assert_eq!(ticks.len(), 3);
        assert!(ticks.is_scheduled(HERE));
        assert!(!ticks.is_scheduled(HERE + IVec3::Y));
        assert!(ticks.is_scheduled_at(HERE, 1, |block| block.is_none()));
        assert!(!ticks.is_scheduled_at(HERE, 2, |block| block.is_none()));
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE, HERE]);
        assert_eq!(ticks.len(), 1);
    }

    #[test]
    fn each_block_at_a_position_keeps_its_own_pending_tick() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule_block(HERE, 2, 0, Some(7));
        ticks.schedule_block(HERE, 1, 0, Some(8));
        assert!(ticks.is_scheduled_block(HERE, Some(7)) && ticks.is_scheduled_block(HERE, Some(8)));
        assert!(!ticks.is_scheduled_block(HERE, None));
        assert_eq!(ticks.len(), 2);
        assert_eq!(
            ticks.snapshot_chunk((0, 0)).iter().map(|tick| (tick.delay, tick.block)).collect::<Vec<_>>(),
            [(1, Some(8)), (2, Some(7))]
        );
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        assert!(ticks.is_scheduled_block(HERE, Some(7)) && !ticks.is_scheduled_block(HERE, Some(8)));
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn a_due_tick_can_be_scheduled_again() {
        let grid = Loaded::with(&[(0, 0)]);
        let mut ticks = TickScheduler::new();
        ticks.schedule(HERE, 1);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(ticks.due_len(), 1);
        ticks.schedule(HERE, 1);
        assert!(ticks.is_scheduled(HERE));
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
        ticks.attach([PendingTick {
            pos: HERE,
            delay: 1,
            block: None,
            queue: TickQueue::Scheduled,
        }]);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE]);
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![other]);
    }

    #[test]
    fn parked_ticks_of_two_blocks_at_one_position_both_fire_once_the_chunk_ticks() {
        let mut grid = Loaded::with(&[(0, 0)]);
        grid.ticking.clear();
        let mut ticks = TickScheduler::new();
        ticks.schedule_block(HERE, 1, 0, Some(1));
        ticks.advance(&grid, PER_CHUNK);
        ticks.schedule_block(HERE, 1, 0, Some(2));
        assert_eq!(ticks.len(), 2);
        ticks.advance(&grid, PER_CHUNK);
        grid.ticking.insert((0, 0));
        ticks.advance(&grid, PER_CHUNK);
        let blocks: Vec<Option<i32>> = (0..ticks.due_len()).filter_map(|index| ticks.due_at(index)).map(|tick| tick.block).collect();
        assert_eq!(blocks, vec![Some(1), Some(2)]);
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
            vec![
                PendingTick {
                    pos: HERE,
                    delay: 8,
                    block: None,
                    queue: TickQueue::Scheduled
                },
                PendingTick {
                    pos: other,
                    delay: 28,
                    block: None,
                    queue: TickQueue::Scheduled
                }
            ]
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
        area.set(&[((0, 0), tick_offsets(1))]);
        assert!(area.contains((1, -1)));
        assert!(!area.contains((2, 0)));
        let mut order = Vec::new();
        area.order(std::iter::empty(), |chunk| area.contains(chunk), &mut order);
        assert_eq!(order.len(), 9);
        area.set(&[((0, 0), tick_offsets(0))]);
        assert!(!area.contains((0, 0)));
    }

    #[test]
    fn a_short_tick_into_a_chunk_that_has_not_ticked_yet_runs_in_the_same_game_tick() {
        let grid = Loaded::with(&[(0, 0), (1, 0)]);
        let mut ticks = TickScheduler::new();
        let other = IVec3::new(20, 10, 5);
        ticks.begin(&grid);
        assert!(ticks.take((0, 0), PER_CHUNK).is_empty());
        ticks.schedule(other, 1);
        ticks.schedule(other + IVec3::Y, 0);
        ticks.schedule(other + IVec3::Z, 2);
        ticks.schedule(HERE, 0);
        assert_eq!(due_positions(&ticks).len(), 0);
        let range = ticks.take((1, 0), PER_CHUNK);
        assert_eq!(range, 0..2);
        assert_eq!(due_positions(&ticks), vec![other + IVec3::Y, other]);
        ticks.end();
        ticks.advance(&grid, PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![HERE, other + IVec3::Z]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn a_random_queue_counts_time_only_while_its_chunk_ticks() {
        let grid = Loaded::with(&[(0, 0), (1, 0)]);
        let mut ticks = TickScheduler::for_queue(TickQueue::Random);
        let other = IVec3::new(20, 10, 5);
        ticks.schedule(HERE, 6);
        ticks.schedule(other, 6);
        for _ in 0..3 {
            ticks.begin_by(&grid, 3);
            ticks.take((0, 0), PER_CHUNK);
            ticks.end();
        }
        assert_eq!(due_positions(&ticks), Vec::<IVec3>::new());
        assert_eq!(ticks.snapshot_chunk((1, 0))[0].delay, 6);
        ticks.begin_by(&grid, 3);
        ticks.take((1, 0), PER_CHUNK);
        assert!(due_positions(&ticks).is_empty());
        ticks.end();
        ticks.begin_by(&grid, 3);
        ticks.take((1, 0), PER_CHUNK);
        assert_eq!(due_positions(&ticks), vec![other]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn the_tick_area_follows_the_bds_offset_list() {
        assert_eq!(
            tick_offsets(2),
            [
                (-1, 2),
                (-1, -2),
                (0, 2),
                (0, -2),
                (1, 2),
                (1, -2),
                (-2, 1),
                (-2, -1),
                (-2, 0),
                (-1, 1),
                (-1, -1),
                (-1, 0),
                (0, 1),
                (0, -1),
                (0, 0),
                (1, 1),
                (1, -1),
                (1, 0),
                (2, 1),
                (2, -1),
                (2, 0)
            ]
        );
        for distance in 1..=8 {
            let listed: FxHashSet<ChunkPos> = tick_offsets(distance).into_iter().collect();
            let shape: FxHashSet<ChunkPos> = (-distance..=distance)
                .flat_map(|x| (-distance..=distance).map(move |z| (x, z)))
                .filter(|&(x, z)| x.abs() + z.abs() <= distance + 1)
                .collect();
            assert_eq!(listed, shape);
            assert_eq!(tick_offsets(distance).len(), (2 * distance * distance + 6 * distance + 1) as usize);
        }
        let mut area = TickArea::default();
        area.set(&[((0, 0), tick_offsets(4))]);
        assert!(area.contains((4, 1)) && area.contains((1, 4)) && area.contains((3, 2)));
        assert!(!area.contains((4, 2)) && !area.contains((2, 4)) && !area.contains((3, 3)));
    }

    #[test]
    fn a_region_ticks_its_own_offsets_around_its_centre() {
        let mut area = TickArea::default();
        area.set(&[((50, 50), vec![(0, 0), (1, 0)])]);
        assert!(area.contains((50, 50)));
        assert!(!area.contains((52, 50)));
        let mut order = ordered(&area, &[]);
        order.sort_unstable();
        assert_eq!(order, vec![(50, 50), (51, 50)]);
        area.set(&[((0, 0), tick_offsets(0))]);
        assert!(!area.contains((50, 50)));
    }

    fn ordered(area: &TickArea, loaded: &[ChunkPos]) -> Vec<ChunkPos> {
        let mut order = Vec::new();
        area.order(loaded.iter().copied(), |chunk| area.contains(chunk), &mut order);
        order
    }

    #[test]
    fn each_centre_visits_its_shuffled_offsets_once_and_shared_chunks_go_to_the_first_centre() {
        let mut area = TickArea::default();
        area.set(&[((0, 0), tick_offsets(1)), ((1, 0), tick_offsets(1))]);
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
