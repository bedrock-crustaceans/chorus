use crate::component::liquid_detection_component::LiquidType;
use crate::component::support_component::{SupportFace, SupportKind};
use crate::component::survival_component::{At, Rule};
use crate::orientation::Orientation;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub trait Surroundings {
    type Block: Copy;

    fn block(&self, position: IVec3) -> Option<Self::Block>;
    fn same_block(&self, a: Self::Block, b: Self::Block) -> bool;
    fn named(&self, block: Self::Block, names: &[CowArc<'static, str>]) -> bool;
    fn tagged(&self, block: Self::Block, tag: &str) -> bool;
    fn held(&self, anchor: Self::Block, face: BlockFace, need: Option<SupportFace>, kind: Option<&SupportKind>) -> bool;
    fn fluid(&self, position: IVec3, block: Self::Block) -> Option<LiquidType>;
    fn solid(&self, block: Self::Block) -> bool;
    fn empty(&self, block: Self::Block) -> bool;
    fn state(&self, block: Self::Block, state: &BlockStateDefinition) -> Option<BlockState>;
    fn facing(&self, block: Self::Block, orientation: &Orientation) -> Option<BlockFace>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Truth {
    Yes,
    No,
    Unknown,
}

impl Truth {
    fn of(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }

    fn not(self) -> Self {
        match self {
            Self::Yes => Self::No,
            Self::No => Self::Yes,
            Self::Unknown => Self::Unknown,
        }
    }

    fn any(values: impl Iterator<Item = Truth>) -> Self {
        let mut result = Self::No;
        for value in values {
            match value {
                Self::Yes => return Self::Yes,
                Self::Unknown => result = Self::Unknown,
                Self::No => {}
            }
        }
        result
    }

    fn all(values: impl Iterator<Item = Truth>) -> Self {
        Self::any(values.map(Self::not)).not()
    }

    fn holds(self) -> bool {
        self != Self::No
    }
}

#[derive(Clone, Copy)]
struct Frame<'a, B> {
    block: B,
    position: IVec3,
    attached: Option<BlockFace>,
    bit: Option<(&'a BlockStateDefinition, i32)>,
}

const SIDES: [BlockFace; 4] = [BlockFace::North, BlockFace::East, BlockFace::South, BlockFace::West];

fn face_of<S: Surroundings>(world: &S, frame: &Frame<S::Block>, at: &At) -> Option<Option<BlockFace>> {
    match at {
        At::Here => Some(None),
        At::Face(face) => Some(Some(*face)),
        At::Facing(orientation) => world.facing(frame.block, orientation).map(Some),
        At::AwayFrom(orientation) => world.facing(frame.block, orientation).map(|face| Some(face.get_opposite())),
        At::Attached => frame.attached.map(Some),
        At::Beside(_) => Some(Some(BlockFace::Down)),
    }
}

fn locate<S: Surroundings>(world: &S, frame: &Frame<S::Block>, at: &At) -> Option<(IVec3, Option<BlockFace>)> {
    if let At::Beside(side) = at {
        return Some((side.step(frame.position), Some(BlockFace::Down)));
    }
    let face = face_of(world, frame, at)?;
    Some((face.map_or(frame.position, |face| face.step(frame.position)), face))
}

fn at_block<S: Surroundings>(world: &S, frame: &Frame<S::Block>, at: &At, test: impl FnOnce(IVec3, Option<BlockFace>, S::Block) -> bool) -> Truth {
    let Some((position, face)) = locate(world, frame, at) else {
        return Truth::No;
    };
    match world.block(position) {
        Some(block) => Truth::of(test(position, face, block)),
        None => Truth::Unknown,
    }
}

fn evaluate<'a, S: Surroundings>(world: &S, rule: &'a Rule, frame: Frame<'a, S::Block>) -> Truth {
    match rule {
        Rule::Always => Truth::Yes,
        Rule::Held { at, need, kind } => at_block(world, &frame, at, |_, face, anchor| {
            face.is_some_and(|face| world.held(anchor, face.get_opposite(), *need, kind.as_ref()))
        }),
        Rule::Named { at, blocks, state } => at_block(world, &frame, at, |_, _, block| {
            world.named(block, blocks) && state.as_ref().is_none_or(|(state, value)| world.state(block, state).as_ref() == Some(value))
        }),
        Rule::Tagged { at, tags } => at_block(world, &frame, at, |_, _, block| tags.iter().any(|tag| world.tagged(block, tag))),
        Rule::Fluid { at, fluid } => at_block(world, &frame, at, |position, _, block| match (world.fluid(position, block), fluid) {
            (Some(own), Some(fluid)) => own == *fluid,
            (own, None) => own.is_some(),
            (None, Some(_)) => false,
        }),
        Rule::Solid { at } => at_block(world, &frame, at, |_, _, block| world.solid(block)),
        Rule::Empty { at } => at_block(world, &frame, at, |_, _, block| world.empty(block)),
        Rule::Itself { at } => at_block(world, &frame, at, |_, _, block| world.same_block(block, frame.block)),
        Rule::ItselfOnFace { at } => at_block(world, &frame, at, |_, _, block| {
            world.same_block(block, frame.block)
                && frame
                    .bit
                    .is_some_and(|(bits, mask)| matches!(world.state(block, bits), Some(BlockState::Int(value)) if value & mask != 0))
        }),
        Rule::State { state, value } => Truth::of(world.state(frame.block, state).as_ref() == Some(value)),
        Rule::Any(rules) => Truth::any(rules.iter().map(|rule| evaluate(world, rule, frame))),
        Rule::All(rules) => Truth::all(rules.iter().map(|rule| evaluate(world, rule, frame))),
        Rule::Not(rule) => evaluate(world, rule, frame).not(),
        Rule::From { at, rule } => match locate(world, &frame, at) {
            Some((position, _)) => evaluate(world, rule, Frame { position, ..frame }),
            None => Truth::No,
        },
        Rule::AnySide(rule) => Truth::any(SIDES.iter().map(|&side| evaluate(world, rule, Frame { attached: Some(side), ..frame }))),
        Rule::EverySide(rule) => Truth::all(SIDES.iter().map(|&side| evaluate(world, rule, Frame { attached: Some(side), ..frame }))),
        Rule::OnFaces { .. } => Truth::of(held_faces_in(world, rule, frame).is_none_or(|(_, held)| held != 0)),
    }
}

fn held_faces_in<'a, S: Surroundings>(world: &S, rule: &'a Rule, frame: Frame<'a, S::Block>) -> Option<(&'a BlockStateDefinition, i32)> {
    let Rule::OnFaces { bits, faces, rule } = rule else {
        return None;
    };
    let Some(BlockState::Int(current)) = world.state(frame.block, bits) else {
        return Some((bits, 0));
    };
    let mut held = current;
    for (bit, &face) in faces.iter().enumerate() {
        let mask = 1 << bit;
        if current & mask != 0
            && !evaluate(
                world,
                rule,
                Frame {
                    attached: Some(face),
                    bit: Some((bits, mask)),
                    ..frame
                },
            )
            .holds()
        {
            held &= !mask;
        }
    }
    Some((bits, held))
}

fn frame<'a, B>(block: B, position: IVec3) -> Frame<'a, B> {
    Frame {
        block,
        position,
        attached: None,
        bit: None,
    }
}

pub fn survives<S: Surroundings>(world: &S, rule: &Rule, block: S::Block, position: IVec3) -> bool {
    evaluate(world, rule, frame(block, position)).holds()
}

pub fn held_faces<'a, S: Surroundings>(world: &S, rule: &'a Rule, block: S::Block, position: IVec3) -> Option<(&'a BlockStateDefinition, i32)> {
    held_faces_in(world, rule, frame(block, position))
}
