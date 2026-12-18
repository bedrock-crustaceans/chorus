use crate::block::BlockId;
use crate::block::component::comparator_component::ComparatorComponent;
use crate::block::component::moving_block_component::MovingBlockComponent;
use crate::block::component::note_block_component::NoteBlockComponent;
use crate::block::component::piston_arm_component::PistonArmComponent;
use crate::level::DimensionId;
use crate::level::block_entity::{BlockEntityAt, Stored};
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::{Component, DetectChangesMut, Entity, Query, ResMut, Resource};
use glam::IVec3;
use nbtx::{Compound, Value, ValueList};
use rustc_hash::FxHashMap;

const NOTE: &str = "note";
const POWERED: &str = "powered";
const OUTPUT_SIGNAL: &str = "OutputSignal";
const STICKY: &str = "Sticky";
const STATE: &str = "State";
const NEW_STATE: &str = "NewState";
const PROGRESS: &str = "Progress";
const LAST_PROGRESS: &str = "LastProgress";
const FINISH_AT: &str = "FinishAt";
const ATTACHED_BLOCKS: &str = "AttachedBlocks";
const BREAK_BLOCKS: &str = "BreakBlocks";
const MOVING_BLOCK: &str = "movingBlock";
const MOVING_BLOCK_EXTRA: &str = "movingBlockExtra";
const PISTON_POS: [&str; 3] = ["pistonPosX", "pistonPosY", "pistonPosZ"];
const EXPANDING: &str = "expanding";
const MOVING_ENTITY: &str = "movingEntity";

fn byte(stored: &Stored, key: &str) -> Option<i8> {
    match stored.get(key) {
        Some(Value::Byte(value)) => Some(*value),
        _ => None,
    }
}

fn int(stored: &Stored, key: &str) -> Option<i32> {
    match stored.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

fn float(stored: &Stored, key: &str) -> Option<f32> {
    match stored.get(key) {
        Some(Value::Float(value)) => Some(*value),
        _ => None,
    }
}

fn compound(stored: &Stored, key: &str) -> Option<Compound> {
    match stored.get(key) {
        Some(Value::Compound(value)) => Some(value.clone()),
        _ => None,
    }
}

fn cells(stored: &Stored, key: &str) -> Vec<IVec3> {
    match stored.get(key) {
        Some(Value::List(ValueList::Int(values))) => values.as_chunks::<3>().0.iter().map(|cell| IVec3::new(cell[0], cell[1], cell[2])).collect(),
        _ => Vec::new(),
    }
}

fn cell_list(cells: &[IVec3]) -> Value {
    Value::List(ValueList::Int(cells.iter().flat_map(|cell| [cell.x, cell.y, cell.z]).collect()))
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub pitch: i8,
    pub powered: bool,
}

impl Note {
    pub fn load(_: &NoteBlockComponent, stored: &Stored) -> Option<Self> {
        Some(Self {
            pitch: byte(stored, NOTE).unwrap_or_default(),
            powered: byte(stored, POWERED) == Some(1),
        })
    }

    pub fn save(&self, tag: &mut Compound) {
        tag.insert(NOTE.into(), Value::Byte(self.pitch));
        tag.insert(POWERED.into(), Value::Byte(self.powered as i8));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Emission {
    pub level: u8,
    pub until: i64,
}

#[derive(Resource, Default)]
pub struct Emissions(pub FxHashMap<(DimensionId, IVec3), Emission>);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComparatorOutput(pub i32);

impl ComparatorOutput {
    pub fn load(_: &ComparatorComponent, stored: &Stored) -> Option<Self> {
        Some(Self(int(stored, OUTPUT_SIGNAL).unwrap_or_default()))
    }

    pub fn save(&self, tag: &mut Compound) {
        tag.insert(OUTPUT_SIGNAL.into(), Value::Int(self.0));
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct PistonArm {
    pub sticky: bool,
    pub state: i8,
    pub new_state: i8,
    pub progress: f32,
    pub last_progress: f32,
    pub finish_at: Option<i64>,
    pub attached: Vec<IVec3>,
    pub breaks: Vec<IVec3>,
}

impl PistonArm {
    pub fn load(_: &PistonArmComponent, stored: &Stored) -> Option<Self> {
        Some(Self {
            sticky: byte(stored, STICKY) == Some(1),
            state: byte(stored, STATE).unwrap_or_default(),
            new_state: byte(stored, NEW_STATE).unwrap_or_default(),
            progress: float(stored, PROGRESS).unwrap_or_default(),
            last_progress: float(stored, LAST_PROGRESS).unwrap_or_default(),
            finish_at: match stored.get(FINISH_AT) {
                Some(Value::Long(at)) => Some(*at),
                _ => None,
            },
            attached: cells(stored, ATTACHED_BLOCKS),
            breaks: cells(stored, BREAK_BLOCKS),
        })
    }

    pub fn save(&self, tag: &mut Compound) {
        tag.insert(STICKY.into(), Value::Byte(self.sticky as i8));
        tag.insert(STATE.into(), Value::Byte(self.state));
        tag.insert(NEW_STATE.into(), Value::Byte(self.new_state));
        tag.insert(PROGRESS.into(), Value::Float(self.progress));
        tag.insert(LAST_PROGRESS.into(), Value::Float(self.last_progress));
        if let Some(at) = self.finish_at {
            tag.insert(FINISH_AT.into(), Value::Long(at));
        }
        tag.insert(ATTACHED_BLOCKS.into(), cell_list(&self.attached));
        tag.insert(BREAK_BLOCKS.into(), cell_list(&self.breaks));
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct MovingBlock {
    pub block: Option<BlockId>,
    pub block_nbt: Option<Compound>,
    pub extra: Option<Compound>,
    pub piston: IVec3,
    pub expanding: bool,
    pub carried: Option<Compound>,
}

impl MovingBlock {
    pub fn load(_: &MovingBlockComponent, stored: &Stored) -> Option<Self> {
        let block_nbt = compound(stored, MOVING_BLOCK);
        let [x, y, z] = PISTON_POS.map(|key| int(stored, key).unwrap_or_default());
        Some(Self {
            block: block_nbt.as_ref().and_then(|tag| stored.resolve_block_tag(tag)).map(BlockId),
            block_nbt,
            extra: compound(stored, MOVING_BLOCK_EXTRA),
            piston: IVec3::new(x, y, z),
            expanding: byte(stored, EXPANDING) == Some(1),
            carried: compound(stored, MOVING_ENTITY),
        })
    }

    pub fn save(&self, tag: &mut Compound) {
        if let Some(block) = &self.block_nbt {
            tag.insert(MOVING_BLOCK.into(), Value::Compound(block.clone()));
        }
        if let Some(extra) = &self.extra {
            tag.insert(MOVING_BLOCK_EXTRA.into(), Value::Compound(extra.clone()));
        }
        for (key, value) in PISTON_POS.into_iter().zip(self.piston.to_array()) {
            tag.insert(key.into(), Value::Int(value));
        }
        tag.insert(EXPANDING.into(), Value::Byte(self.expanding as i8));
        if let Some(carried) = &self.carried {
            tag.insert(MOVING_ENTITY.into(), Value::Compound(carried.clone()));
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = Carries)]
pub struct CarriedBy(pub Entity);

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = CarriedBy, linked_spawn)]
pub struct Carries(Vec<Entity>);

impl Carries {
    pub fn first(&self) -> Option<Entity> {
        self.0.first().copied()
    }
}

#[derive(Resource)]
pub struct Staged<C>(pub FxHashMap<(DimensionId, IVec3), C>);

impl<C> Default for Staged<C> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

pub fn apply_staged<C: Component<Mutability = Mutable> + PartialEq>(mut staged: ResMut<Staged<C>>, at: BlockEntityAt, mut components: Query<&mut C>) {
    for ((dimension, position), value) in staged.0.drain() {
        let Some(mut component) = at.get(dimension, position).and_then(|entity| components.get_mut(entity).ok()) else {
            continue;
        };
        component.set_if_neq(value);
    }
}
