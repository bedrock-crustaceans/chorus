use super::component::{Component, Repeater};
use super::devices::{self, Contacts, Environment, TORCH_BURNOUT_WINDOW, TickContext};
use super::effects::{Effect, Effects, Moving};
use super::inventory::{self, Contents};
use super::pistons;
use super::power::{COMPARATOR_SIGNAL_KEY, Grid};
use super::sound;
use super::table::RedstoneBlocks;
use super::tripwire;
use super::wire;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::durability::max_durability;
use crate::level::level::Level;
use crate::level::player_data::StoredItem;
use crate::level::{BlockUpdatedMessage, LevelSoundMessage};
use crate::world::interaction::BlockUseMessage;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Resource;
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use tracing::warn;

pub type Cell = (i32, IVec3);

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
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Ignition {
    pub dimension: i32,
    pub position: IVec3,
    pub explosive: ExplosiveComponent,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct Shove {
    pub dimension: i32,
    pub cells: Vec<IVec3>,
    pub direction: BlockFace,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct Ejection {
    pub dimension: i32,
    pub from: IVec3,
    pub facing: BlockFace,
    pub item: StoredItem,
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Collection {
    pub dimension: i32,
    pub hopper: IVec3,
}

#[derive(Default)]
pub struct Inbox {
    pub changes: Vec<Cell>,
    pub due: Vec<Cell>,
    pub uses: Vec<BlockUseMessage>,
    pub placements: Vec<(Cell, Component)>,
    pub contacts: Vec<(Cell, Contacts)>,
    pub containers: Vec<Cell>,
}

#[derive(Resource, Default)]
pub struct RedstoneState {
    queue: VecDeque<Cell>,
    queued: FxHashMap<Cell, bool>,
    dirty_wires: Vec<(Cell, bool)>,
    dirty_lookup: FxHashMap<Cell, usize>,
    own_changes: FxHashSet<(i32, IVec3, i32)>,
    sensed: Vec<(Cell, Contacts)>,
    contacts: FxHashMap<Cell, Contacts>,
    torch_toggles: FxHashMap<Cell, VecDeque<i64>>,
    random: u64,
    deferring: bool,
}

impl RedstoneState {
    pub fn recent_torch_toggles(&self, cell: Cell, now: i64) -> usize {
        self.torch_toggles.get(&cell).map_or(0, |toggles| toggles.iter().filter(|at| now - **at < TORCH_BURNOUT_WINDOW).count())
    }

    fn record_torch_toggle(&mut self, cell: Cell, now: i64) {
        let toggles = self.torch_toggles.entry(cell).or_default();
        toggles.push_back(now);
        while toggles.front().is_some_and(|at| now - *at >= TORCH_BURNOUT_WINDOW) {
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

    pub fn take_own_changes(&mut self) -> FxHashSet<(i32, IVec3, i32)> {
        std::mem::take(&mut self.own_changes)
    }
}

pub struct Engine<'a> {
    pub level: &'a mut Level,
    pub blocks: &'a RedstoneBlocks,
    pub state: &'a mut RedstoneState,
    pub now: i64,
    pub environment: Environment,
    pub limits: Limits,
    pub changes: Vec<BlockUpdatedMessage>,
    pub sounds: Vec<LevelSoundMessage>,
    pub destroyed: Vec<Destroyed>,
    pub entity_changes: Vec<Cell>,
    pub structural: Vec<Cell>,
    pub ejections: Vec<Ejection>,
    pub collections: Vec<Collection>,
    pub relocations: Vec<(i32, IVec3, IVec3)>,
    pub shoves: Vec<Shove>,
    pub ignitions: Vec<Ignition>,
    effects: Effects,
    settled: FxHashSet<Cell>,
    scratch: Vec<IVec3>,
}

impl<'a> Engine<'a> {
    pub fn new(level: &'a mut Level, blocks: &'a RedstoneBlocks, state: &'a mut RedstoneState, now: i64, environment: Environment, limits: Limits) -> Self {
        Self {
            level,
            blocks,
            state,
            now,
            environment,
            limits,
            changes: Vec::new(),
            sounds: Vec::new(),
            destroyed: Vec::new(),
            entity_changes: Vec::new(),
            structural: Vec::new(),
            ejections: Vec::new(),
            collections: Vec::new(),
            relocations: Vec::new(),
            shoves: Vec::new(),
            ignitions: Vec::new(),
            effects: Effects::default(),
            settled: FxHashSet::default(),
            scratch: Vec::new(),
        }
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

    fn notify_around(&mut self, dimension: i32, position: IVec3, topology: bool) {
        let mut targets = std::mem::take(&mut self.scratch);
        {
            let grid = Grid::new(self.level, self.blocks, dimension);
            let mut consider = |cell: IVec3| {
                if grid.component(cell).is_some() {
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

    fn observe(&mut self, dimension: i32, position: IVec3) {
        for facing in BlockFace::ALL {
            let observer_position = position - facing.offset();
            let watching = Grid::new(self.level, self.blocks, dimension).component(observer_position);
            if let Some(Component::Observer(observer)) = watching
                && observer.facing == facing
            {
                devices::observe(observer_position, observer, &mut self.effects);
                self.apply(dimension);
            }
        }
    }

    pub fn block_changed(&mut self, dimension: i32, position: IVec3) {
        self.announce(dimension, position, true);
    }

    fn announce(&mut self, dimension: i32, position: IVec3, topology: bool) {
        self.notify_around(dimension, position, topology);
        self.observe(dimension, position);
    }

    pub fn due(&mut self, dimension: i32, position: IVec3) {
        let grid = Grid::new(self.level, self.blocks, dimension);
        let Some(component) = grid.component(position) else {
            return;
        };
        let context = TickContext {
            environment: self.environment,
            contacts: self.state.contacts.get(&(dimension, position)).copied().unwrap_or_default(),
            recent_torch_toggles: self.state.recent_torch_toggles((dimension, position), self.now),
            now: self.now,
        };
        devices::tick(&grid, position, component, context, &mut self.effects);
        self.apply(dimension);
    }

    pub fn use_block(&mut self, dimension: i32, position: IVec3) -> bool {
        let Some(component) = Grid::new(self.level, self.blocks, dimension).component(position) else {
            return false;
        };
        match component {
            Component::Lever(lever) => devices::lever_toggle(position, lever, &mut self.effects),
            Component::Button(button) => devices::button_press(position, button, &mut self.effects),
            Component::Comparator(comparator) => super::diode::comparator_toggle(position, comparator, &mut self.effects),
            Component::Repeater(repeater) => self.effects.set(
                position,
                Component::Repeater(Repeater {
                    delay: (repeater.delay + 1) % 4,
                    ..repeater
                }),
            ),
            Component::Daylight(detector) => devices::daylight_toggle(position, detector, self.environment, &mut self.effects),
            Component::Door(door) => devices::door_set(&Grid::new(self.level, self.blocks, dimension), position, door, !door.open, &mut self.effects),
            Component::Trapdoor(trapdoor) => devices::trapdoor_set(&Grid::new(self.level, self.blocks, dimension), position, trapdoor, !trapdoor.open, &mut self.effects),
            Component::NoteBlock => super::notes::tune(&Grid::new(self.level, self.blocks, dimension), position, &mut self.effects),
            Component::Gate(gate) => devices::gate_set(&Grid::new(self.level, self.blocks, dimension), position, gate, !gate.open, &mut self.effects),
            _ => return false,
        }
        self.apply(dimension);
        true
    }

    pub fn contact(&mut self, dimension: i32, position: IVec3, contacts: Contacts) {
        self.state.contacts.insert((dimension, position), contacts);
        let plate = Grid::new(self.level, self.blocks, dimension).component(position);
        match plate {
            Some(Component::Plate(plate)) => devices::plate_contact(position, plate, contacts, &mut self.effects),
            Some(Component::Tripwire(wire)) => tripwire::string_contact(&Grid::new(self.level, self.blocks, dimension), position, wire, contacts, &mut self.effects),
            _ => return,
        }
        self.apply(dimension);
    }

    pub fn process(&mut self, inbox: Inbox) {
        self.state.contacts.extend(inbox.contacts.iter().copied());
        for (dimension, position) in inbox.changes {
            self.block_changed(dimension, position);
        }
        for ((dimension, position), component) in inbox.placements {
            self.replace(dimension, position, component);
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
        let grid = Grid::new(self.level, self.blocks, dimension);
        let Some(component) = grid.component(position) else {
            return;
        };
        match component {
            Component::Wire(_) => {
                if devices::is_supported(&grid, position, component) {
                    self.mark_wire((dimension, position), refresh);
                } else {
                    self.effects.break_block(position);
                }
            }
            other => devices::evaluate(&grid, position, other, &mut self.effects),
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
            let solved = wire::solve(&Grid::new(self.level, self.blocks, dimension), position, refresh);
            work += solved.covered.len();
            covered.extend(solved.covered.iter().map(|covered| (dimension, *covered)));
            self.settled.extend(solved.covered.iter().map(|covered| (dimension, *covered)));
            for (changed, wire) in solved.changes {
                self.replace(dimension, changed, Component::Wire(wire));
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

    fn apply(&mut self, dimension: i32) {
        let mut pending = std::mem::take(&mut self.effects);
        for effect in pending.drain() {
            match effect {
                Effect::Set(position, component) => self.replace(dimension, position, component),
                Effect::Break(position) => self.destroy(dimension, position),
                Effect::SetBlock(position, block_id) => self.replace_block(dimension, position, block_id),
                Effect::StoreEntity(position, entity) => {
                    self.level.set_block_entity(dimension, position.x, position.y, position.z, entity);
                    self.entity_changes.push((dimension, position));
                }
                Effect::Schedule { position, delay, priority } => self.schedule(dimension, position, delay, priority),
                Effect::Sound { position, name, data } => self.sounds.push(LevelSoundMessage {
                    dimension_id: dimension,
                    name,
                    position: position.as_vec3() + Vec3::splat(0.5),
                    data,
                }),
                Effect::ComparatorOutput { position, signal } => self.store_comparator_output(dimension, position, signal),
                Effect::Shove { cells, direction } => self.shoves.push(Shove { dimension, cells, direction }),
                Effect::Ignite(position) => self.light(dimension, position),
                Effect::SetMoving(moving) => self.set_moving(dimension, moving),
                Effect::FinishMoving(position) => self.finish_moving(dimension, position),
                Effect::Aligned { position, interval } => {
                    let delay = interval - self.now.rem_euclid(interval);
                    self.schedule(dimension, position, delay, 0);
                }
                Effect::Move { from, to, entering } => self.move_item(dimension, from, to, entering, None),
                Effect::Launch { from, facing, dropper } => self.launch(dimension, from, facing, dropper),
                Effect::Collect(hopper) => self.collect(dimension, hopper),
            }
        }
        self.effects = pending;
    }

    fn schedule(&mut self, dimension: i32, position: IVec3, delay: i64, priority: i8) {
        if let Some(target) = self.level.dimension_mut(dimension) {
            target.schedule_tick_with_priority(position, delay.max(0) as u64, priority);
        }
    }

    fn write_block(&mut self, dimension: i32, position: IVec3, block_id: i32) -> bool {
        let entity = self.level.get_block_entity(dimension, position.x, position.y, position.z).cloned();
        let changed = self
            .level
            .dimension_mut(dimension)
            .is_some_and(|target| target.set_block(position.x, position.y, position.z, 0, block_id));
        if !changed {
            return false;
        }
        if let Some(entity) = entity {
            self.level.set_block_entity(dimension, position.x, position.y, position.z, entity);
        }
        self.state.own_changes.insert((dimension, position, block_id));
        self.changes.push(BlockUpdatedMessage {
            dimension_id: dimension,
            x: position.x,
            y: position.y,
            z: position.z,
            layer: 0,
            block_id,
        });
        true
    }

    fn replace(&mut self, dimension: i32, position: IVec3, component: Component) {
        let previous = Grid::new(self.level, self.blocks, dimension).block(position);
        if let Some(block_id) = self.blocks.id_like(component, previous) {
            self.replace_block(dimension, position, block_id);
        }
    }

    fn replace_block(&mut self, dimension: i32, position: IVec3, block_id: i32) {
        let previous = Grid::new(self.level, self.blocks, dimension).block(position);
        if !self.write_block(dimension, position, block_id) {
            return;
        }
        let before = previous.and_then(|block| self.blocks.component(block));
        let after = self.blocks.component(block_id);
        if let (Some(Component::Torch(old)), Some(Component::Torch(new))) = (before, after)
            && old.lit != new.lit
        {
            self.state.record_torch_toggle((dimension, position), self.now);
        }
        let power_only = matches!((before, after), (Some(Component::Wire(_)), Some(Component::Wire(_))));
        if !power_only {
            self.settled.clear();
            self.structural.push((dimension, position));
        }
        let topology = previous.is_none_or(|block| self.blocks.topology(block) != self.blocks.topology(block_id));
        let silent = !topology && !previous.is_some_and(|block| self.blocks.emits(block)) && !self.blocks.emits(block_id);
        if silent {
            self.observe(dimension, position);
        } else {
            self.announce(dimension, position, topology);
        }
    }

    fn destroy(&mut self, dimension: i32, position: IVec3) {
        let Some(previous) = Grid::new(self.level, self.blocks, dimension).block(position) else {
            return;
        };
        if self.write_block(dimension, position, self.blocks.air()) {
            self.level.remove_block_entity(dimension, position.x, position.y, position.z);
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

    fn contents_changed(&mut self, dimension: i32, position: IVec3) {
        self.entity_changes.push((dimension, position));
        self.notify_around(dimension, position, false);
    }

    fn contents_written(&mut self, dimension: i32, contents: &Contents) {
        for position in contents.positions() {
            self.contents_changed(dimension, position);
        }
    }

    fn move_item(&mut self, dimension: i32, from: IVec3, to: IVec3, entering: BlockFace, slot: Option<usize>) {
        if let Some(positions) = inventory::move_one(self.level, self.blocks, dimension, from, to, entering, slot) {
            for position in positions {
                self.contents_changed(dimension, position);
            }
        }
    }

    fn collect(&mut self, dimension: i32, hopper: IVec3) {
        if Contents::read(self.level, self.blocks, dimension, BlockFace::Up.step(hopper)).is_none() {
            self.collections.push(Collection { dimension, hopper });
        }
    }

    fn launch(&mut self, dimension: i32, from: IVec3, facing: BlockFace, dropper: bool) {
        let Some(mut contents) = Contents::read(self.level, self.blocks, dimension, from) else {
            return;
        };
        let roll = self.state.next_random();
        let Some(slot) = contents.random_occupied(roll) else {
            self.effects.sound(from, sound::DISPENSER_FAIL, 0);
            self.apply(dimension);
            return;
        };
        let front = facing.step(from);
        if dropper && Contents::read(self.level, self.blocks, dimension, front).is_some() {
            self.move_item(dimension, from, front, facing.get_opposite(), Some(slot));
            return;
        }
        if !dropper && self.dispense_special(dimension, &mut contents, slot, front) {
            contents.write(self.level, dimension);
            self.contents_written(dimension, &contents);
            self.effects.sound(from, sound::DISPENSER_LAUNCH, 0);
            self.apply(dimension);
            return;
        }
        let Some(item) = contents.take_one(slot) else {
            return;
        };
        contents.write(self.level, dimension);
        self.contents_written(dimension, &contents);
        self.ejections.push(Ejection { dimension, from, facing, item });
        self.effects.sound(from, sound::DISPENSER_LAUNCH, 0);
        self.apply(dimension);
    }

    fn dispense_special(&mut self, dimension: i32, contents: &mut Contents, slot: usize, front: IVec3) -> bool {
        let Some(name) = contents.item(slot).map(|item| item.name.clone()) else {
            return false;
        };
        if let Some(explosive) = self.blocks.explosive_item(&name) {
            contents.take_one(slot);
            self.ignitions.push(Ignition {
                dimension,
                position: front,
                explosive,
            });
            return true;
        }
        let ahead = Grid::new(self.level, self.blocks, dimension).block(front);
        if !ahead.is_some_and(|block| self.blocks.ignites(block, &name)) {
            return false;
        }
        match max_durability(&name) {
            Some(durability) => contents.wear_one(slot, durability as i16),
            None => {
                contents.take_one(slot);
            }
        }
        self.light(dimension, front);
        true
    }

    fn set_moving(&mut self, dimension: i32, moving: Moving) {
        let Some(moving_block) = self.blocks.moving() else {
            return;
        };
        let Moving {
            position,
            from,
            block,
            entity,
            piston,
            expanding,
        } = moving;
        if entity.is_some() {
            self.relocations.push((dimension, from, position));
            if Grid::new(self.level, self.blocks, dimension).block(from) == Some(self.blocks.air()) && self.level.remove_block_entity(dimension, from.x, from.y, from.z) {
                self.entity_changes.push((dimension, from));
            }
        }
        self.level.remove_block_entity(dimension, position.x, position.y, position.z);
        self.replace_block(dimension, position, moving_block);
        let entity = pistons::moving_entity(position, block, self.blocks.block_nbt(block), entity, piston, expanding);
        self.level.set_block_entity(dimension, position.x, position.y, position.z, entity);
        self.entity_changes.push((dimension, position));
    }

    fn finish_moving(&mut self, dimension: i32, position: IVec3) {
        let Some(block) = pistons::moving_block_id(self.level, dimension, position) else {
            return;
        };
        let carried = pistons::carried_entity(self.level, dimension, position);
        self.level.remove_block_entity(dimension, position.x, position.y, position.z);
        self.replace_block(dimension, position, block);
        if let Some(carried) = carried {
            self.level.set_block_entity(dimension, position.x, position.y, position.z, carried);
            self.entity_changes.push((dimension, position));
        }
    }

    fn light(&mut self, dimension: i32, position: IVec3) {
        let Some(explosive) = Grid::new(self.level, self.blocks, dimension).block(position).and_then(|block| self.blocks.explosive(block)) else {
            return;
        };
        self.replace_block(dimension, position, self.blocks.air());
        self.ignitions.push(Ignition { dimension, position, explosive });
    }

    fn store_comparator_output(&mut self, dimension: i32, position: IVec3, signal: u8) {
        let previous = Grid::new(self.level, self.blocks, dimension).comparator_signal(position);
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String("Comparator".into()));
        tag.insert("x".into(), nbtx::Value::Int(position.x));
        tag.insert("y".into(), nbtx::Value::Int(position.y));
        tag.insert("z".into(), nbtx::Value::Int(position.z));
        tag.insert(COMPARATOR_SIGNAL_KEY.into(), nbtx::Value::Int(signal as i32));
        self.level.set_block_entity(dimension, position.x, position.y, position.z, nbtx::Value::Compound(tag));
        if previous != signal {
            self.notify_around(dimension, position, false);
        }
    }
}
