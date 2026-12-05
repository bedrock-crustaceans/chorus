use super::reaction::{AnalogOutput, SignalReaction, SignalReactions};
use crate::block::BlockId;
use crate::block::block_permutation::BlockPermutation;
use crate::block::component::collision_box_component::CollisionBoxComponent;
use crate::block::component::collision_boxes_component::CollisionBoxesComponent;
use crate::block::component::signal_component::{Active, ContactArea, Orientation, Output, Placement, Role, SignalComponent, face_bit};
use crate::block::component::solid_component::SolidComponent;
use crate::block::component::transparent_component::TransparentComponent;
use crate::block::state::block_state::BlockState;
use crate::core::math::enums::block_face::BlockFace;
use crate::registry::block_registry::BlockRegistry;
use glam::Vec3;
use rustc_hash::FxHashMap;
use std::sync::Arc;

pub const MAX_POWER: u8 = 15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Connection {
    #[default]
    None,
    Side,
    Up,
}

impl Connection {
    pub const fn is_connected(self) -> bool {
        !matches!(self, Connection::None)
    }

    const ALL: [Connection; 3] = [Connection::None, Connection::Side, Connection::Up];

    const fn code(self) -> usize {
        match self {
            Connection::None => 0,
            Connection::Side => 1,
            Connection::Up => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WireState {
    pub power: u8,
    pub connections: [Connection; 4],
}

impl WireState {
    pub const fn unconnected(power: u8) -> Self {
        Self {
            power,
            connections: [Connection::None; 4],
        }
    }

    pub fn connection(&self, facing: BlockFace) -> Connection {
        BlockFace::HORIZONTAL
            .iter()
            .position(|candidate| *candidate == facing)
            .map_or(Connection::None, |slot| self.connections[slot])
    }

    pub fn is_dot(&self) -> bool {
        self.connections.iter().all(|connection| !connection.is_connected())
    }

    fn code(&self) -> usize {
        self.power as usize * 81 + self.connections.iter().rev().fold(0, |code, connection| code * 3 + connection.code())
    }

    fn output(&self, toward: BlockFace) -> u8 {
        if self.power == 0 {
            return 0;
        }
        match toward {
            BlockFace::Down => self.power,
            BlockFace::Up => 0,
            horizontal => {
                let connected = |facing: BlockFace| self.connection(facing).is_connected();
                let points_there = self.is_dot() || (connected(horizontal) && !connected(horizontal.rotate_y_cw()) && !connected(horizontal.rotate_y_ccw()));
                if points_there { self.power } else { 0 }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Inert,
    Device,
    Wire,
    Piston,
    PistonArm,
    Moving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Topology {
    conducts: bool,
    kind: Kind,
    wire_mask: u8,
    facing: Option<BlockFace>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    pub kind: Kind,
    pub family: u32,
    pub weak: [u8; 6],
    pub strong: [u8; 6],
    pub stored: u8,
    pub wire_mask: u8,
    pub facing: Option<BlockFace>,
    pub support: Option<BlockFace>,
    pub conducts: bool,
    pub notifies: bool,
    pub diode: bool,
    pub observes: bool,
    pub active: bool,
    pub sticky: bool,
    pub level: u8,
    pub wire: WireState,
    pub contact: Option<ContactArea>,
    pub placement: Option<Placement>,
    pub reaction: Option<u16>,
    pub analog: Option<u16>,
    pub toggle_window: i64,
    shapes_wire: bool,
}

pub const INERT: Signal = Signal {
    kind: Kind::Inert,
    family: u32::MAX,
    weak: [0; 6],
    strong: [0; 6],
    stored: 0,
    wire_mask: 0,
    facing: None,
    support: None,
    conducts: false,
    notifies: false,
    diode: false,
    observes: false,
    active: false,
    sticky: false,
    level: 0,
    wire: WireState::unconnected(0),
    contact: None,
    placement: None,
    reaction: None,
    analog: None,
    toggle_window: 0,
    shapes_wire: false,
};

impl Signal {
    pub const fn is_participant(&self) -> bool {
        !matches!(self.kind, Kind::Inert)
    }

    pub const fn is_wire(&self) -> bool {
        matches!(self.kind, Kind::Wire)
    }

    pub fn weak(&self, toward: BlockFace) -> u8 {
        self.weak[toward.get_index()]
    }

    pub fn strong(&self, toward: BlockFace) -> u8 {
        self.strong[toward.get_index()]
    }

    pub fn stores_toward(&self, toward: BlockFace) -> bool {
        self.stored & face_bit(toward) != 0
    }

    pub fn connects_wire(&self, from_wire: BlockFace) -> bool {
        self.wire_mask & face_bit(from_wire) != 0
    }

    pub fn topology(&self) -> Topology {
        Topology {
            conducts: self.conducts,
            kind: if self.is_participant() && !self.is_wire() { Kind::Device } else { self.kind },
            wire_mask: self.wire_mask,
            facing: self.facing.filter(|_| self.shapes_wire),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Family {
    pub identifier: String,
    pub profile: SignalComponent,
}

#[derive(Default)]
pub struct SignalTable {
    entries: FxHashMap<BlockId, Signal>,
    families: Vec<Family>,
    transitions: FxHashMap<(BlockId, u16, i32), BlockId>,
    twins: FxHashMap<BlockId, BlockId>,
    state_keys: FxHashMap<String, u16>,
    enum_values: FxHashMap<String, i32>,
    wires: FxHashMap<u32, Vec<Option<BlockId>>>,
    moving: Option<BlockId>,
    first_blocks: FxHashMap<String, BlockId>,
    reactions: Vec<Arc<dyn SignalReaction>>,
    analogs: Vec<Arc<dyn AnalogOutput>>,
}

const ENUM_BASE: i32 = 1 << 20;

fn flag(permutation: &BlockPermutation, name: &str) -> Option<bool> {
    match permutation.get_state_value(name)? {
        BlockState::Bool(value) => Some(*value),
        BlockState::Int(value) => Some(*value != 0),
        BlockState::Enum(_) => None,
    }
}

fn number(permutation: &BlockPermutation, name: &str) -> Option<i32> {
    match permutation.get_state_value(name)? {
        BlockState::Int(value) => Some(*value),
        BlockState::Bool(value) => Some(*value as i32),
        BlockState::Enum(_) => None,
    }
}

fn text<'a>(permutation: &'a BlockPermutation, name: &str) -> Option<&'a str> {
    match permutation.get_state_value(name)? {
        BlockState::Enum(value) => Some(value.as_ref()),
        _ => None,
    }
}

fn decode_facing(permutation: &BlockPermutation, orientation: Orientation) -> Option<BlockFace> {
    match orientation {
        Orientation::Indexed(name, faces) => faces.get(usize::try_from(number(permutation, name)?).ok()?).copied(),
        Orientation::Named(name, table) => {
            let value = text(permutation, name)?;
            table.iter().find(|(candidate, _)| *candidate == value).map(|(_, face)| *face)
        }
    }
}

fn decode_wire(permutation: &BlockPermutation, states: &crate::block::component::signal_component::WireStates) -> Option<WireState> {
    let mut connections = [Connection::None; 4];
    for (slot, name) in states.connections.iter().enumerate() {
        let value = text(permutation, name)?;
        connections[slot] = Connection::ALL[states.values.iter().position(|candidate| *candidate == value)?];
    }
    Some(WireState {
        power: u8::try_from(number(permutation, states.power)?).ok()?,
        connections,
    })
}

pub fn is_conductor(registry: &BlockRegistry, block_id: BlockId) -> bool {
    let Some(components) = registry.get_components(block_id) else {
        return true;
    };
    let solid = components.get::<SolidComponent>().is_none_or(|component| component.solid);
    let opaque = components.get::<TransparentComponent>().is_none_or(|component| !component.transparent);
    let full_cube = match components.get::<CollisionBoxesComponent>() {
        Some(boxes) => boxes.volumes.iter().any(|volume| volume.size.cmpge(Vec3::ONE).all()),
        None => components
            .get::<CollisionBoxComponent>()
            .is_none_or(|component| component.enabled && component.size.cmpge(Vec3::ONE).all()),
    };
    solid && opaque && full_cube
}

fn first_face(mask: u8) -> Option<BlockFace> {
    BlockFace::ALL.into_iter().find(|face| mask & face_bit(*face) != 0)
}

fn faces_with(mask: u8, value: u8) -> [u8; 6] {
    BlockFace::ALL.map(|face| if mask & face_bit(face) != 0 { value } else { 0 })
}

fn compile(permutation: &BlockPermutation, profile: &SignalComponent, family: u32, conducts: bool) -> Option<Signal> {
    if let Some((name, wanted)) = profile.requires
        && flag(permutation, name)? != wanted
    {
        return None;
    }
    let facing = match profile.orientation {
        Some(orientation) => Some(decode_facing(permutation, orientation)?),
        None => None,
    };
    let active = match profile.active {
        Active::Always => true,
        Active::Never => false,
        Active::Flag(name) => flag(permutation, name)?,
    };
    let level = match profile.output {
        Output::Level(name) => u8::try_from(number(permutation, name)?).ok()?,
        _ => 0,
    };
    let output = match profile.output {
        Output::None | Output::Stored => 0,
        Output::Constant(value) if active => value,
        Output::Constant(_) => 0,
        Output::Level(_) => level,
    };
    let weak_mask = profile.weak.mask(facing);
    let strong_mask = profile.strong.mask(facing);
    let (kind, wire, sticky) = match profile.role {
        Role::Device => (Kind::Device, WireState::default(), false),
        Role::Wire(states) => (Kind::Wire, decode_wire(permutation, &states)?, false),
        Role::Piston { sticky, .. } => (Kind::Piston, WireState::default(), sticky),
        Role::PistonArm { sticky } => (Kind::PistonArm, WireState::default(), sticky),
        Role::Moving => (Kind::Moving, WireState::default(), false),
    };
    let (weak, strong) = if kind == Kind::Wire {
        let outputs = BlockFace::ALL.map(|face| wire.output(face));
        (outputs, outputs)
    } else {
        (faces_with(weak_mask, output), faces_with(strong_mask, output))
    };
    Some(Signal {
        kind,
        family,
        weak,
        strong,
        stored: if matches!(profile.output, Output::Stored) && active { weak_mask } else { 0 },
        wire_mask: profile.wire_connects.mask(facing),
        facing,
        support: first_face(profile.support.mask(facing)),
        conducts,
        notifies: profile.notifies,
        diode: profile.diode,
        observes: profile.observes,
        active,
        sticky,
        level,
        wire,
        contact: profile.contact,
        placement: profile.placement,
        reaction: None,
        analog: None,
        toggle_window: 0,
        shapes_wire: profile.wire_connects.is_relative(),
    })
}

impl SignalTable {
    pub fn from_registry(registry: &BlockRegistry, reactions: &SignalReactions) -> Self {
        let mut permutations: Vec<&BlockPermutation> = registry.permutations().collect();
        permutations.sort_unstable_by(|first, second| (first.get_identifier(), first.get_index()).cmp(&(second.get_identifier(), second.get_index())));
        let mut table = Self::default();
        let mut family_of: FxHashMap<String, u32> = FxHashMap::default();
        let mut reaction_of: FxHashMap<&str, u16> = FxHashMap::default();
        let mut analog_of: FxHashMap<&str, u16> = FxHashMap::default();
        let mut profiled: Vec<(&BlockPermutation, u32)> = Vec::new();
        for permutation in permutations {
            let block_id = BlockId(permutation.get_hash());
            let conducts = is_conductor(registry, block_id);
            let profile = registry.component::<SignalComponent>(block_id).copied();
            let compiled = profile.and_then(|profile| {
                let family = *family_of.entry(permutation.get_identifier().to_owned()).or_insert_with(|| {
                    table.families.push(Family {
                        identifier: permutation.get_identifier().to_owned(),
                        profile,
                    });
                    table.families.len() as u32 - 1
                });
                profiled.push((permutation, family));
                table.first_blocks.entry(permutation.get_identifier().to_owned()).or_insert(block_id);
                let reaction = profile.reaction.and_then(|key| {
                    let reaction = reactions.get(key)?;
                    Some(*reaction_of.entry(key).or_insert_with(|| {
                        table.reactions.push(reaction.clone());
                        table.reactions.len() as u16 - 1
                    }))
                });
                let analog = profile.analog.and_then(|key| {
                    let analog = reactions.analog(key)?;
                    Some(*analog_of.entry(key).or_insert_with(|| {
                        table.analogs.push(analog.clone());
                        table.analogs.len() as u16 - 1
                    }))
                });
                compile(permutation, &profile, family, conducts).map(|signal| Signal {
                    reaction,
                    analog,
                    toggle_window: reaction.map_or(0, |index| table.reactions[index as usize].toggle_window()),
                    ..signal
                })
            });
            match compiled {
                Some(signal) => {
                    if signal.kind == Kind::Moving {
                        table.moving.get_or_insert(block_id);
                    }
                    if signal.kind == Kind::Wire {
                        table.wires.entry(signal.family).or_insert_with(|| vec![None; 16 * 81])[signal.wire.code()] = Some(block_id);
                    }
                    table.entries.insert(block_id, signal);
                }
                None if conducts => {
                    table.entries.insert(block_id, Signal { conducts, ..INERT });
                }
                None => {}
            }
        }
        table.link(registry, &profiled);
        table
    }

    fn state_key(&mut self, name: &str) -> u16 {
        let next = self.state_keys.len() as u16;
        *self.state_keys.entry(name.to_owned()).or_insert(next)
    }

    fn value_code(&mut self, value: &BlockState) -> i32 {
        match value {
            BlockState::Bool(value) => *value as i32,
            BlockState::Int(value) => *value,
            BlockState::Enum(value) => {
                let next = ENUM_BASE + self.enum_values.len() as i32;
                *self.enum_values.entry(value.to_string()).or_insert(next)
            }
        }
    }

    fn link(&mut self, registry: &BlockRegistry, profiled: &[(&BlockPermutation, u32)]) {
        let mut by_family: FxHashMap<u32, Vec<&BlockPermutation>> = FxHashMap::default();
        for (permutation, family) in profiled {
            by_family.entry(*family).or_default().push(permutation);
        }
        let mut families: Vec<_> = by_family.into_iter().collect();
        families.sort_unstable_by_key(|(family, _)| *family);
        for (family, members) in families {
            if matches!(self.families[family as usize].profile.role, Role::Wire(_)) {
                continue;
            }
            let mut index: FxHashMap<Vec<(u16, i32)>, BlockId> = FxHashMap::default();
            let mut values: FxHashMap<u16, Vec<i32>> = FxHashMap::default();
            let mut vectors = Vec::with_capacity(members.len());
            for permutation in &members {
                let mut vector: Vec<(u16, i32)> = permutation.get_states().iter().map(|(name, value)| (self.state_key(name), self.value_code(value))).collect();
                vector.sort_unstable();
                for (key, value) in &vector {
                    let seen = values.entry(*key).or_default();
                    if !seen.contains(value) {
                        seen.push(*value);
                    }
                }
                index.insert(vector.clone(), BlockId(permutation.get_hash()));
                vectors.push((BlockId(permutation.get_hash()), vector));
            }
            for (block_id, vector) in &vectors {
                for (slot, (key, _)) in vector.iter().enumerate() {
                    for value in &values[key] {
                        let mut changed = vector.clone();
                        changed[slot].1 = *value;
                        if let Some(target) = index.get(&changed) {
                            self.transitions.insert((*block_id, *key, *value), *target);
                        }
                    }
                }
            }
            if let Some(twin) = self.families[family as usize].profile.twin {
                for permutation in &members {
                    let states: Vec<(&str, BlockState)> = permutation.get_states().iter().map(|(name, value)| (name.as_ref(), value.clone())).collect();
                    if let Some(target) = registry.get_block_id_lenient(twin, &states) {
                        self.twins.insert(BlockId(permutation.get_hash()), target);
                    }
                }
            }
        }
    }

    pub fn get(&self, block_id: BlockId) -> &Signal {
        self.entries.get(&block_id).unwrap_or(&INERT)
    }

    pub fn find(&self, block_id: BlockId) -> Option<&Signal> {
        self.entries.get(&block_id).filter(|signal| signal.is_participant())
    }

    pub fn family(&self, signal: &Signal) -> Option<&Family> {
        self.families.get(signal.family as usize)
    }

    pub fn reaction(&self, signal: &Signal) -> Option<&dyn SignalReaction> {
        self.reactions.get(signal.reaction? as usize).map(|reaction| reaction.as_ref())
    }

    pub fn analog(&self, signal: &Signal) -> Option<&dyn AnalogOutput> {
        self.analogs.get(signal.analog? as usize).map(|analog| analog.as_ref())
    }

    pub fn reaction_key(&self, signal: &Signal) -> Option<&'static str> {
        self.family(signal)?.profile.reaction
    }

    pub fn arm_block(&self, piston: &Signal, facing: BlockFace) -> Option<BlockId> {
        let Role::Piston { arm, .. } = self.family(piston)?.profile.role else {
            return None;
        };
        self.with_facing(*self.first_blocks.get(arm)?, facing, false)
    }

    pub fn moving(&self) -> Option<BlockId> {
        self.moving
    }

    pub fn participants(&self) -> impl Iterator<Item = (BlockId, &Signal)> {
        self.entries.iter().filter(|(_, signal)| signal.is_participant()).map(|(block, signal)| (*block, signal))
    }

    pub fn wire_block(&self, family: u32, wire: WireState) -> Option<BlockId> {
        self.wires.get(&family).and_then(|codec| codec.get(wire.code()).copied().flatten())
    }

    fn transition(&self, block_id: BlockId, name: &str, value: i32) -> Option<BlockId> {
        let key = *self.state_keys.get(name)?;
        self.transitions.get(&(block_id, key, value)).copied()
    }

    pub fn with_flag(&self, block_id: BlockId, name: &str, value: bool) -> Option<BlockId> {
        self.transition(block_id, name, value as i32)
    }

    pub fn with_number(&self, block_id: BlockId, name: &str, value: i32) -> Option<BlockId> {
        self.transition(block_id, name, value)
    }

    pub fn with_value(&self, block_id: BlockId, name: &str, value: &str) -> Option<BlockId> {
        self.transition(block_id, name, *self.enum_values.get(value)?)
    }

    pub fn twin(&self, block_id: BlockId) -> Option<BlockId> {
        self.twins.get(&block_id).copied()
    }

    pub fn with_facing(&self, block_id: BlockId, facing: BlockFace, second: bool) -> Option<BlockId> {
        let signal = self.find(block_id)?;
        match self.family(signal)?.profile.orientation? {
            Orientation::Indexed(name, faces) => self.with_number(block_id, name, faces.iter().position(|face| *face == facing)? as i32),
            Orientation::Named(name, table) => {
                let mut candidates = table.iter().filter(|(_, face)| *face == facing);
                let first = candidates.next()?;
                let picked = if second { candidates.next().unwrap_or(first) } else { first };
                self.with_value(block_id, name, picked.0)
            }
        }
    }

    pub fn with_active(&self, block_id: BlockId, active: bool) -> Option<BlockId> {
        let signal = self.find(block_id)?;
        if signal.active == active {
            return Some(block_id);
        }
        let profile = self.family(signal)?.profile;
        if let Active::Flag(name) = profile.active {
            return self.with_flag(block_id, name, active);
        }
        let mut twin = self.twin(block_id)?;
        let twin_profile = self.families.iter().find(|family| registry_identifier_matches(family, profile.twin))?.profile;
        if let Some((name, wanted)) = twin_profile.requires {
            twin = self.with_flag(twin, name, wanted)?;
        }
        match signal.facing {
            Some(facing) => self.with_facing(twin, facing, false),
            None => Some(twin),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn registry_identifier_matches(family: &Family, identifier: Option<&str>) -> bool {
    identifier.is_some_and(|identifier| family.identifier == identifier)
}

#[cfg(test)]
mod tests;
