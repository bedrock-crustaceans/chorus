use super::devices::{Contacts, Environment};
use super::effects::{Effect, Effects, Moving, PistonMotion, SoundData};
use super::entities::Emission;
use super::inventory::{self, BlockEntityStore, Contents, LevelEntities};
use super::pistons;
use super::power::{Grid, Registries};
use super::reaction::{BlockReaction, SignalContext, Strike};
use super::signal::{Kind, Signal, WireState};
use super::sound;
use super::table::RedstoneBlocks;
use super::wire;
use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::support;
use crate::block::tick::TickQueue;
use crate::block_edit::block_use::BlockUsed;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionAccessMut;
use crate::level::DimensionId;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::world::tnt::{self, Ignition};
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Resource;
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use tracing::warn;

pub type Cell = (DimensionId, IVec3);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub updates: usize,
    pub wires: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { updates: 4096, wires: 16384 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destroyed {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct Shove {
    pub dimension: DimensionId,
    pub motion: PistonMotion,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct Ejection {
    pub dimension: DimensionId,
    pub from: IVec3,
    pub facing: BlockFace,
    pub item: ItemStack,
}

#[derive(Default)]
pub struct Inbox {
    pub changes: Vec<Cell>,
    pub due: Vec<Cell>,
    pub uses: Vec<BlockUsed>,
    pub contacts: Vec<(Cell, Contacts)>,
    pub containers: Vec<Cell>,
    pub strikes: Vec<(Cell, Strike)>,
    pub views: Vec<(Cell, usize)>,
}

#[derive(Resource, Default)]
pub struct RedstoneState {
    queue: VecDeque<Cell>,
    queued: FxHashMap<Cell, bool>,
    dirty_wires: Vec<(Cell, bool)>,
    dirty_lookup: FxHashMap<Cell, usize>,
    own_changes: FxHashSet<(DimensionId, IVec3, BlockId)>,
    sensed: Vec<(Cell, Contacts)>,
    contacts: FxHashMap<Cell, Contacts>,
    toggles: FxHashMap<Cell, VecDeque<i64>>,
    random: u64,
    deferring: bool,
}

impl RedstoneState {
    pub fn recent_toggles(&self, cell: Cell, now: i64, window: i64) -> usize {
        self.toggles.get(&cell).map_or(0, |toggles| toggles.iter().filter(|at| now - **at < window).count())
    }

    fn record_toggle(&mut self, cell: Cell, now: i64, window: i64) {
        let toggles = self.toggles.entry(cell).or_default();
        toggles.push_back(now);
        while toggles.front().is_some_and(|at| now - *at >= window) {
            toggles.pop_front();
        }
    }

    pub fn next_random(&mut self) -> u64 {
        let mut value = self.random.max(0x9E37_79B9_7F4A_7C15);
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.random = value;
        value
    }

    pub fn clear_contacts(&mut self) {
        self.contacts.clear();
    }

    pub fn set_sensed(&mut self, sensed: FxHashMap<Cell, Contacts>) {
        self.sensed = sensed.into_iter().collect();
    }

    pub fn take_sensed(&mut self) -> Vec<(Cell, Contacts)> {
        std::mem::take(&mut self.sensed)
    }

    pub fn pending(&self) -> usize {
        self.queue.len() + self.dirty_wires.len()
    }

    pub fn take_own_changes(&mut self) -> FxHashSet<(DimensionId, IVec3, BlockId)> {
        std::mem::take(&mut self.own_changes)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub nbt: nbtx::Compound,
}

#[derive(Clone, Copy, Debug)]
pub struct Relocation {
    pub dimension: DimensionId,
    pub from: IVec3,
    pub to: IVec3,
    pub block: BlockId,
}

pub struct Engine<'a> {
    pub level: &'a mut dyn DimensionAccessMut,
    pub containers: &'a mut dyn BlockEntityStore,
    pub blocks: &'a RedstoneBlocks,
    pub registries: Registries<'a>,
    pub state: &'a mut RedstoneState,
    pub now: i64,
    pub environments: FxHashMap<DimensionId, Environment>,
    pub limits: Limits,
    pub changes: Vec<BlockUpdated>,
    pub sounds: Vec<LevelSoundRequest>,
    pub destroyed: Vec<Destroyed>,
    pub structural: Vec<Cell>,
    pub ejections: Vec<Ejection>,
    pub relocations: Vec<Relocation>,
    pub arrivals: Vec<Arrival>,
    pub shoves: Vec<Shove>,
    pub ignitions: Vec<Ignition>,
    effects: Effects,
    settled: FxHashSet<Cell>,
    scratch: Vec<IVec3>,
    still_pistons: FxHashSet<DimensionId>,
}

impl<'a> Engine<'a> {
    pub fn new(
        level: &'a mut dyn DimensionAccessMut,
        containers: &'a mut dyn BlockEntityStore,
        registries: Registries<'a>,
        state: &'a mut RedstoneState,
        now: i64,
        environments: FxHashMap<DimensionId, Environment>,
        limits: Limits,
    ) -> Self {
        Self {
            level,
            containers,
            blocks: registries.signals,
            registries,
            state,
            now,
            environments,
            limits,
            changes: Vec::new(),
            sounds: Vec::new(),
            destroyed: Vec::new(),
            structural: Vec::new(),
            ejections: Vec::new(),
            relocations: Vec::new(),
            arrivals: Vec::new(),
            shoves: Vec::new(),
            ignitions: Vec::new(),
            effects: Effects::default(),
            settled: FxHashSet::default(),
            scratch: Vec::new(),
            still_pistons: FxHashSet::default(),
        }
    }

    pub fn without_pistons(mut self, dimensions: impl IntoIterator<Item = DimensionId>) -> Self {
        self.still_pistons.extend(dimensions);
        self
    }

    fn pistons_move(&self, dimension: DimensionId) -> bool {
        !self.still_pistons.contains(&dimension)
    }

    fn enqueue(&mut self, cell: Cell, refresh: bool) {
        if self.settled.contains(&cell) {
            return;
        }
        match self.state.queued.entry(cell) {
            Entry::Occupied(mut queued) => *queued.get_mut() |= refresh,
            Entry::Vacant(vacant) => {
                vacant.insert(refresh);
                self.state.queue.push_back(cell);
            }
        }
    }

    fn mark_wire(&mut self, cell: Cell, refresh: bool) {
        match self.state.dirty_lookup.entry(cell) {
            Entry::Occupied(marked) => self.state.dirty_wires[*marked.get()].1 |= refresh,
            Entry::Vacant(vacant) => {
                vacant.insert(self.state.dirty_wires.len());
                self.state.dirty_wires.push((cell, refresh));
            }
        }
    }

    fn notify_around(&mut self, dimension: DimensionId, position: IVec3, topology: bool) {
        let mut targets = std::mem::take(&mut self.scratch);
        {
            let grid = Grid::new(self.level, &*self.containers, self.registries, dimension);
            let mut consider = |cell: IVec3| {
                if grid.signal(cell).is_participant() {
                    targets.push(cell);
                }
            };
            consider(position);
            if topology {
                for side in BlockFace::HORIZONTAL {
                    let beside = side.step(position);
                    consider(BlockFace::Up.step(beside));
                    consider(BlockFace::Down.step(beside));
                }
            }
            for side in BlockFace::ALL {
                let neighbour = side.step(position);
                consider(neighbour);
                if grid.is_conductor(neighbour) {
                    for far in BlockFace::ALL.into_iter().filter(|far| *far != side.get_opposite()) {
                        consider(far.step(neighbour));
                    }
                }
            }
        }
        for cell in targets.drain(..) {
            self.enqueue((dimension, cell), topology);
        }
        self.scratch = targets;
    }

    fn observe(&mut self, dimension: DimensionId, position: IVec3) {
        for facing in BlockFace::ALL {
            let observer_position = position - facing.offset();
            let watching = Grid::new(self.level, &*self.containers, self.registries, dimension).signal(observer_position);
            if watching.observes && watching.facing == Some(facing) {
                self.react(dimension, observer_position, |reaction, cx| {
                    reaction.observed(cx);
                    true
                });
                self.apply(dimension);
            }
        }
    }

    pub fn block_changed(&mut self, dimension: DimensionId, position: IVec3) {
        self.release_emission(dimension, position);
        self.announce(dimension, position, true);
    }

    fn announce(&mut self, dimension: DimensionId, position: IVec3, topology: bool) {
        self.notify_around(dimension, position, topology);
        self.observe(dimension, position);
    }

    fn react(&mut self, dimension: DimensionId, position: IVec3, act: impl FnOnce(&BlockReaction, &mut SignalContext) -> bool) -> Option<bool> {
        let grid = Grid::new(self.level, &*self.containers, self.registries, dimension);
        let block = grid.block(position)?;
        let signals = self.blocks.signals();
        let signal = signals.get(block);
        let reaction = signals.reaction(signal)?;
        let cell = (dimension, position);
        let mut cx = SignalContext {
            grid: &grid,
            position,
            block,
            signal,
            now: self.now,
            environment: self.environments.get(&dimension).copied().unwrap_or_default(),
            contacts: self.state.contacts.get(&cell).copied().unwrap_or_default(),
            recent_toggles: self.state.recent_toggles(cell, self.now, signal.toggle_window),
            fx: &mut self.effects,
        };
        Some(act(reaction, &mut cx))
    }

    pub fn due(&mut self, dimension: DimensionId, position: IVec3) {
        if self
            .react(dimension, position, |reaction, cx| {
                reaction.scheduled(cx);
                true
            })
            .is_some()
        {
            self.apply(dimension);
            return;
        }
        let grid = Grid::new(self.level, &*self.containers, self.registries, dimension);
        if grid.signal(position).kind == Kind::Piston && self.pistons_move(dimension) {
            pistons::tick(&grid, position, self.now, &mut self.effects);
            self.apply(dimension);
        }
    }

    pub fn use_block(&mut self, dimension: DimensionId, position: IVec3) -> bool {
        let handled = self.react(dimension, position, |reaction, cx| reaction.used(cx)) == Some(true);
        if handled {
            self.apply(dimension);
        }
        handled
    }

    pub fn contact(&mut self, dimension: DimensionId, position: IVec3, contacts: Contacts) {
        self.state.contacts.insert((dimension, position), contacts);
        if self
            .react(dimension, position, |reaction, cx| {
                reaction.touched(cx, contacts);
                true
            })
            .is_some()
        {
            self.apply(dimension);
        }
    }

    pub fn strike(&mut self, dimension: DimensionId, position: IVec3, strike: Strike) {
        if self
            .react(dimension, position, |reaction, cx| {
                reaction.struck(cx, strike);
                true
            })
            .is_some()
        {
            self.apply(dimension);
        }
    }

    pub fn container_changed(&mut self, dimension: DimensionId, position: IVec3) {
        self.notify_around(dimension, position, false);
    }

    pub fn view(&mut self, dimension: DimensionId, position: IVec3, viewers: usize) {
        if self
            .react(dimension, position, |reaction, cx| {
                reaction.viewed(cx, viewers);
                true
            })
            .is_some()
        {
            self.apply(dimension);
        }
    }

    pub fn process(&mut self, inbox: Inbox) {
        self.state.contacts.extend(inbox.contacts.iter().copied());
        for (dimension, position) in inbox.changes {
            self.block_changed(dimension, position);
        }
        for (dimension, position) in inbox.due {
            self.due(dimension, position);
        }
        for message in inbox.uses {
            self.use_block(message.dimension, message.position);
        }
        for (dimension, position) in inbox.containers {
            self.notify_around(dimension, position, false);
        }
        for ((dimension, position), contacts) in inbox.contacts {
            self.contact(dimension, position, contacts);
        }
        for ((dimension, position), strike) in inbox.strikes {
            self.strike(dimension, position, strike);
        }
        for ((dimension, position), viewers) in inbox.views {
            self.view(dimension, position, viewers);
        }
    }

    pub fn run(&mut self) {
        let mut updates = self.limits.updates;
        let mut wires = self.limits.wires;
        loop {
            while updates > 0
                && let Some(cell) = self.state.queue.pop_front()
            {
                let refresh = self.state.queued.remove(&cell).unwrap_or(false);
                updates -= 1;
                self.evaluate(cell, refresh);
            }
            if updates == 0 || wires == 0 || self.state.dirty_wires.is_empty() {
                break;
            }
            wires = wires.saturating_sub(self.solve_wires(wires));
        }
        let pending = self.state.pending();
        if pending > 0 && !self.state.deferring {
            warn!(
                "redstone ran out of its budget ({} updates, {} wires per tick), {pending} updates wait for the next tick",
                self.limits.updates, self.limits.wires
            );
        }
        self.state.deferring = pending > 0;
    }

    fn evaluate(&mut self, (dimension, position): Cell, refresh: bool) {
        let grid = Grid::new(self.level, &*self.containers, self.registries, dimension);
        let signal = grid.signal(position);
        let supported = grid
            .block(position)
            .is_none_or(|block| support::is_supported(self.registries.blocks, block, position, |cell| grid.block(cell)));
        if !supported {
            return;
        }
        if signal.is_wire() {
            self.mark_wire((dimension, position), refresh);
        } else if signal.reaction.is_some() {
            self.react(dimension, position, |reaction, cx| {
                reaction.changed(cx);
                true
            });
        } else {
            match signal.kind {
                Kind::Piston if self.pistons_move(dimension) => pistons::evaluate(&grid, position, &mut self.effects),
                Kind::PistonArm if self.pistons_move(dimension) => pistons::evaluate_arm(&grid, position, &mut self.effects),
                _ => {}
            }
        }
        self.apply(dimension);
    }

    fn solve_wires(&mut self, budget: usize) -> usize {
        let mut dirty = std::mem::take(&mut self.state.dirty_wires);
        self.state.dirty_lookup.clear();
        dirty.sort_by_key(|(_, refresh)| !refresh);
        let mut covered: FxHashSet<Cell> = FxHashSet::default();
        let mut work = 0;
        let mut dirty = dirty.into_iter();
        for ((dimension, position), refresh) in dirty.by_ref() {
            if covered.contains(&(dimension, position)) {
                continue;
            }
            let solved = wire::solve(&Grid::new(self.level, &*self.containers, self.registries, dimension), position, refresh);
            work += solved.covered.len();
            covered.extend(solved.covered.iter().map(|covered| (dimension, *covered)));
            self.settled.extend(solved.covered.iter().map(|covered| (dimension, *covered)));
            for (changed, wire) in solved.changes {
                self.replace_wire(dimension, changed, wire);
            }
            if work >= budget {
                break;
            }
        }
        for (cell, refresh) in dirty {
            if !covered.contains(&cell) {
                self.mark_wire(cell, refresh);
            }
        }
        work
    }

    fn apply(&mut self, dimension: DimensionId) {
        let mut pending = std::mem::take(&mut self.effects);
        for effect in pending.drain() {
            match effect {
                Effect::Break(position) => self.destroy(dimension, position),
                Effect::SetBlock(position, block_id) => self.replace_block(dimension, position, block_id),
                Effect::SetNote(position, note) => self.containers.set_note(dimension, position, note),
                Effect::SetPiston(position, piston) => self.containers.set_piston(dimension, position, piston),
                Effect::Schedule { position, delay, priority } => self.schedule(dimension, position, delay, priority),
                Effect::Sound { position, name, data } => {
                    let data = match data {
                        SoundData::Block => Grid::new(self.level, &*self.containers, self.registries, dimension).block(position).map_or(-1, BlockId::raw),
                        SoundData::Value(value) => value,
                    };
                    self.sounds.push(LevelSoundRequest {
                        dimension,
                        name: name.into(),
                        position: position.as_vec3() + Vec3::splat(0.5),
                        data,
                        source: None,
                    });
                }
                Effect::ComparatorOutput { position, signal } => self.store_comparator_output(dimension, position, signal),
                Effect::Emit { position, emission } => self.store_emission(dimension, position, emission),
                Effect::Shove(motion) => self.shoves.push(Shove { dimension, motion }),
                Effect::Ignite(position) => self.light(dimension, position),
                Effect::SetMoving(moving) => self.set_moving(dimension, moving),
                Effect::FinishMoving(position) => self.finish_moving(dimension, position),
                Effect::Launch { from, facing, dropper } => self.launch(dimension, from, facing, dropper),
            }
        }
        self.effects = pending;
    }

    fn schedule(&mut self, dimension: DimensionId, position: IVec3, delay: i64, priority: i8) {
        if let Some(target) = self.level.dimension_mut(dimension)
            && !target.is_queued(TickQueue::Scheduled, position, None)
        {
            target.schedule_tick_with_priority(position, delay.max(0) as u64, priority);
        }
    }

    fn write_block(&mut self, dimension: DimensionId, position: IVec3, block_id: BlockId) -> bool {
        let changed = self.level.dimension_mut(dimension).is_some_and(|target| target.set_block(position.into(), 0, block_id));
        if !changed {
            return false;
        }
        self.state.own_changes.insert((dimension, position, block_id));
        self.changes.push(BlockUpdated {
            dimension,
            pos: position.into(),
            layer: 0,
            block: block_id,
        });
        true
    }

    fn replace_wire(&mut self, dimension: DimensionId, position: IVec3, wire: WireState) {
        let family = Grid::new(self.level, &*self.containers, self.registries, dimension).signal(position).family;
        if let Some(block_id) = self.blocks.signals().wire_block(family, wire) {
            self.replace_block(dimension, position, block_id);
        }
    }

    fn replace_block(&mut self, dimension: DimensionId, position: IVec3, block_id: BlockId) {
        let previous = Grid::new(self.level, &*self.containers, self.registries, dimension).block(position);
        if !self.write_block(dimension, position, block_id) {
            return;
        }
        let signals = self.blocks.signals();
        let (old, new) = (previous.map(|block| signals.get(block)), signals.get(block_id));
        if let Some(old) = old
            && old.toggle_window > 0
            && new.toggle_window > 0
            && old.active != new.active
        {
            self.state.record_toggle((dimension, position), self.now, new.toggle_window);
        }
        let power_only = old.is_some_and(Signal::is_wire) && new.is_wire();
        if !power_only {
            self.settled.clear();
            self.structural.push((dimension, position));
        }
        let topology = old.is_none_or(|old| old.topology() != new.topology());
        let silent = !topology && !old.is_some_and(|old| old.notifies) && !new.notifies;
        if silent {
            self.observe(dimension, position);
        } else {
            self.announce(dimension, position, topology);
        }
    }

    fn destroy(&mut self, dimension: DimensionId, position: IVec3) {
        let Some(previous) = Grid::new(self.level, &*self.containers, self.registries, dimension).block(position) else {
            return;
        };
        if self.write_block(dimension, position, self.blocks.air()) {
            self.destroyed.push(Destroyed {
                dimension,
                position,
                block_id: previous,
            });
            self.structural.push((dimension, position));
            self.settled.clear();
            self.block_changed(dimension, position);
        }
    }

    fn contents_changed(&mut self, dimension: DimensionId, position: IVec3) {
        self.notify_around(dimension, position, false);
    }

    fn contents_written(&mut self, dimension: DimensionId, contents: &Contents) {
        for position in contents.positions() {
            self.contents_changed(dimension, position);
        }
    }

    fn move_item(&mut self, dimension: DimensionId, from: IVec3, to: IVec3, entering: BlockFace, slot: Option<usize>) {
        let mut store = LevelEntities {
            level: &*self.level,
            containers: &mut *self.containers,
        };
        let registries = inventory::Registries {
            blocks: self.registries.blocks,
            items: self.registries.items,
            recipes: self.registries.recipes,
        };
        if let Some(positions) = inventory::move_one(&mut store, &registries, dimension, from, to, entering, slot) {
            for position in positions {
                self.contents_changed(dimension, position);
            }
        }
    }

    fn launch(&mut self, dimension: DimensionId, from: IVec3, facing: BlockFace, dropper: bool) {
        let Some(mut contents) = Contents::read(self.level, self.containers, self.registries.blocks, dimension, from) else {
            return;
        };
        let roll = self.state.next_random();
        let Some(slot) = contents.random_occupied(roll) else {
            self.effects.sound(from, sound::DISPENSER_FAIL, SoundData::Block);
            self.apply(dimension);
            return;
        };
        let front = facing.step(from);
        if dropper && Contents::read(self.level, self.containers, self.registries.blocks, dimension, front).is_some() {
            self.move_item(dimension, from, front, facing.get_opposite(), Some(slot));
            return;
        }
        if !dropper && self.dispense_special(dimension, &mut contents, slot, front) {
            contents.write(self.containers, dimension);
            self.contents_written(dimension, &contents);
            self.effects.sound(front, sound::DISPENSER_LAUNCH, SoundData::Block);
            self.apply(dimension);
            return;
        }
        let Some(item) = contents.take_one(slot) else {
            return;
        };
        contents.write(self.containers, dimension);
        self.contents_written(dimension, &contents);
        self.ejections.push(Ejection { dimension, from, facing, item });
        self.effects.sound(front, sound::DISPENSER_LAUNCH, SoundData::Block);
        self.apply(dimension);
    }

    fn dispense_special(&mut self, dimension: DimensionId, contents: &mut Contents, slot: usize, front: IVec3) -> bool {
        let Some(name) = contents.item(slot).and_then(|item| self.registries.items.identifier(item.id)).map(str::to_owned) else {
            return false;
        };
        if let Some(explosive) = tnt::explosive_item(self.registries.blocks, &name) {
            contents.take_one(slot);
            self.ignitions.push(Ignition {
                dimension,
                position: front,
                explosive,
            });
            return true;
        }
        let ahead = Grid::new(self.level, &*self.containers, self.registries, dimension).block(front);
        let blocks = self.registries.blocks;
        if !ahead.is_some_and(|block| tnt::explosive(blocks, block).is_some() && tnt::ignites(blocks, block, &name)) {
            return false;
        }
        match self.registries.items.durability_of(&name) {
            Some(durability) => contents.wear_one(slot, durability),
            None => {
                contents.take_one(slot);
            }
        }
        self.light(dimension, front);
        true
    }

    fn set_moving(&mut self, dimension: DimensionId, moving: Moving) {
        let Some(moving_block) = self.blocks.signals().moving() else {
            return;
        };
        let Moving {
            position,
            from,
            block,
            piston,
            expanding,
        } = moving;
        if self.registries.blocks.has_component::<BlockEntityComponent>(block) {
            self.relocations.push(Relocation { dimension, from, to: position, block });
        }
        self.replace_block(dimension, position, moving_block);
        let block_nbt = match self.blocks.block_nbt(block) {
            Some(nbtx::Value::Compound(tag)) => Some(tag),
            _ => None,
        };
        self.containers.set_moving_block(dimension, position, pistons::moving_block(block, block_nbt, piston, expanding));
    }

    fn finish_moving(&mut self, dimension: DimensionId, position: IVec3) {
        let Some(moving) = self.containers.moving_block(dimension, position) else {
            return;
        };
        let Some(block) = moving.block else {
            return;
        };
        let carried = pistons::carried_entity(moving, position);
        self.replace_block(dimension, position, block);
        if let Some(carried) = carried {
            self.arrivals.push(Arrival { dimension, position, nbt: carried });
        }
    }

    fn light(&mut self, dimension: DimensionId, position: IVec3) {
        let Some(explosive) = Grid::new(self.level, &*self.containers, self.registries, dimension)
            .block(position)
            .and_then(|block| tnt::explosive(self.registries.blocks, block))
        else {
            return;
        };
        self.replace_block(dimension, position, self.blocks.air());
        self.ignitions.push(Ignition { dimension, position, explosive });
    }

    fn release_emission(&mut self, dimension: DimensionId, position: IVec3) {
        let signal = Grid::new(self.level, &*self.containers, self.registries, dimension).signal(position);
        if signal.emitted_weak | signal.emitted_strong == 0 && self.containers.emitted(dimension, position).is_some() {
            self.containers.set_emitted(dimension, position, Emission::default());
        }
    }

    fn store_emission(&mut self, dimension: DimensionId, position: IVec3, emission: Emission) {
        let previous = self.containers.emitted(dimension, position).map_or(0, |emitted| emitted.level);
        self.containers.set_emitted(dimension, position, emission);
        if previous != emission.level {
            self.notify_around(dimension, position, false);
        }
    }

    fn store_comparator_output(&mut self, dimension: DimensionId, position: IVec3, signal: u8) {
        let previous = Grid::new(self.level, &*self.containers, self.registries, dimension).comparator_signal(position);
        self.containers.set_comparator_output(dimension, position, i32::from(signal));
        if previous != signal {
            self.notify_around(dimension, position, false);
        }
    }
}
