use atomicow::CowArc;
use glam::IVec3;

use super::blocks::{BlockId, Blocks};
use super::chunk::region::BlockView;
use chorus_block::component::liquid_detection_component::LiquidType;
use chorus_block::component::support_component::{SupportFace, SupportKind};
use chorus_block::orientation::Orientation;
use chorus_block::state::block_state::{BlockState, BlockStateDefinition};
use chorus_block::state::common::CORAL_DIRECTION;
use chorus_block::survival::{self, Surroundings, survives};
use chorus_core::math::enums::block_face::BlockFace;
use chorus_vanilla_data::block_id::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    pub const ALL: [Direction; 6] = [Self::Down, Self::Up, Self::North, Self::South, Self::West, Self::East];
    pub const HORIZONTAL: [Direction; 4] = [Self::North, Self::East, Self::South, Self::West];

    pub fn offset(self) -> IVec3 {
        match self {
            Self::Down => IVec3::NEG_Y,
            Self::Up => IVec3::Y,
            Self::North => IVec3::NEG_Z,
            Self::South => IVec3::Z,
            Self::West => IVec3::NEG_X,
            Self::East => IVec3::X,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    pub fn block_face(self) -> BlockFace {
        match self {
            Self::Down => BlockFace::Down,
            Self::Up => BlockFace::Up,
            Self::North => BlockFace::North,
            Self::South => BlockFace::South,
            Self::West => BlockFace::West,
            Self::East => BlockFace::East,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fluid {
    Water,
    Lava,
}

pub fn fluid_at(blocks: &Blocks, block: BlockId) -> Option<Fluid> {
    let entry = blocks.entry(block);
    if entry.name.as_ref() == WATER || entry.flooded {
        Some(Fluid::Water)
    } else if entry.name.as_ref() == LAVA {
        Some(Fluid::Lava)
    } else {
        None
    }
}

pub fn vine_bit(face: Direction) -> i32 {
    match face {
        Direction::South => 1,
        Direction::West => 2,
        Direction::North => 4,
        Direction::East => 8,
        _ => 0,
    }
}

pub fn multiface_bit(face: Direction) -> i32 {
    match face {
        Direction::Down => 1,
        Direction::Up => 2,
        Direction::South => 4,
        Direction::West => 8,
        Direction::North => 16,
        Direction::East => 32,
    }
}

pub fn from_legacy_direction(value: i32) -> Direction {
    match value {
        1 => Direction::West,
        2 => Direction::North,
        3 => Direction::East,
        _ => Direction::South,
    }
}

pub fn coral_fan_facing(blocks: &Blocks, fan: BlockId) -> Direction {
    match blocks.int(fan, &CORAL_DIRECTION) {
        Some(1) => Direction::East,
        Some(2) => Direction::North,
        Some(3) => Direction::South,
        _ => Direction::West,
    }
}

struct Around<'a, R: ?Sized> {
    region: &'a R,
}

impl<R: BlockView + ?Sized> Surroundings for Around<'_, R> {
    type Block = BlockId;

    fn block(&self, position: IVec3) -> Option<BlockId> {
        Some(self.region.get(position))
    }

    fn same_block(&self, a: BlockId, b: BlockId) -> bool {
        self.region.blocks().same_kind(a, b)
    }

    fn named(&self, block: BlockId, names: &[CowArc<'static, str>]) -> bool {
        let name = self.region.blocks().name_of(block);
        names.iter().any(|own| own.as_ref() == name)
    }

    fn tagged(&self, block: BlockId, tag: &str) -> bool {
        self.region.blocks().has_block_tag(block, tag)
    }

    fn held(&self, anchor: BlockId, face: BlockFace, need: Option<SupportFace>, kind: Option<&SupportKind>) -> bool {
        self.region.blocks().holds(anchor, face, need, kind)
    }

    fn fluid(&self, _position: IVec3, block: BlockId) -> Option<LiquidType> {
        fluid_at(self.region.blocks(), block).map(|fluid| match fluid {
            Fluid::Water => LiquidType::WATER,
            Fluid::Lava => LiquidType::LAVA,
        })
    }

    fn solid(&self, block: BlockId) -> bool {
        self.region.blocks().entry(block).solid
    }

    fn empty(&self, block: BlockId) -> bool {
        self.region.blocks().is_air(block)
    }

    fn state(&self, block: BlockId, state: &BlockStateDefinition) -> Option<BlockState> {
        self.region.blocks().state(block, state).cloned()
    }

    fn facing(&self, block: BlockId, orientation: &Orientation) -> Option<BlockFace> {
        self.region.blocks().facing(block, orientation)
    }
}

pub fn can_survive(region: &(impl BlockView + ?Sized), block: BlockId, pos: IVec3) -> bool {
    let blocks = region.blocks();
    let entry = blocks.entry(block);
    if entry.upper == Some(true) {
        let below = region.get(pos - IVec3::Y);
        return blocks.same_kind(below, block) && blocks.entry(below).upper != Some(true);
    }
    entry.survival.as_ref().is_none_or(|rule| survives(&Around { region }, rule, block, pos))
}

pub fn held_faces(region: &(impl BlockView + ?Sized), block: BlockId, pos: IVec3) -> Option<i32> {
    let rule = region.blocks().entry(block).survival.as_ref()?;
    survival::held_faces(&Around { region }, rule, block, pos).map(|(_, held)| held)
}
