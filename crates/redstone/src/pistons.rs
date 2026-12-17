use super::effects::{Effects, Moving, PistonMotion, SoundData};
use super::entities::{MovingBlock, PistonArm};
use super::power::{Grid, Wires};
use super::signal::{Kind, Signal};
use super::sound;
use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::moveable_component::MoveableComponent;
use crate::block::component::moveable_component::Movement;
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;
use nbtx::{Compound, Value};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piston {
    pub facing: BlockFace,
    pub sticky: bool,
}

pub fn part(signal: &Signal, kind: Kind) -> Option<Piston> {
    (signal.kind == kind).then_some(Piston {
        facing: signal.facing?,
        sticky: signal.sticky,
    })
}

fn part_at(grid: &Grid, position: IVec3, kind: Kind) -> Option<Piston> {
    part(grid.signal(position), kind)
}

pub fn piston_at(grid: &Grid, position: IVec3) -> Option<Piston> {
    part_at(grid, position, Kind::Piston)
}

pub fn arm_at(grid: &Grid, position: IVec3) -> Option<Piston> {
    part_at(grid, position, Kind::PistonArm)
}

pub const PUSH_LIMIT: usize = 12;
pub const PISTON_DELAY: i64 = 1;
pub const MOVE_TICKS: i64 = 2;
const STATE_RETRACTED: i8 = 0;
const STATE_EXTENDING: i8 = 1;
const STATE_EXTENDED: i8 = 2;
const STATE_RETRACTING: i8 = 3;

fn animating(sticky: bool, state: i8, new_state: i8, finish_at: i64, attached: &[IVec3]) -> PistonArm {
    PistonArm {
        sticky,
        state,
        new_state,
        finish_at: Some(finish_at),
        attached: attached.to_vec(),
        ..PistonArm::default()
    }
}

fn at_rest(sticky: bool, extended: bool) -> PistonArm {
    let (state, progress) = if extended { (STATE_EXTENDED, 1.0) } else { (STATE_RETRACTED, 0.0) };
    PistonArm {
        sticky,
        state,
        new_state: state,
        progress,
        last_progress: progress,
        ..PistonArm::default()
    }
}

pub fn moving_block(block: BlockId, block_nbt: Option<Compound>, piston: IVec3, expanding: bool) -> MovingBlock {
    MovingBlock {
        block: Some(block),
        block_nbt,
        piston,
        expanding,
        ..MovingBlock::default()
    }
}

pub fn carried_entity(moving: &MovingBlock, position: IVec3) -> Option<Compound> {
    let mut carried = moving.carried.clone()?;
    carried.insert("x".into(), Value::Int(position.x));
    carried.insert("y".into(), Value::Int(position.y));
    carried.insert("z".into(), Value::Int(position.z));
    Some(carried)
}

fn stored(grid: &Grid, position: IVec3) -> PistonArm {
    grid.containers.piston(grid.dimension, position).cloned().unwrap_or_default()
}

pub fn is_extended(grid: &Grid, position: IVec3) -> bool {
    stored(grid, position).state == STATE_EXTENDED
}

fn is_busy(grid: &Grid, position: IVec3) -> bool {
    stored(grid, position).state != STATE_RETRACTED
}

fn should_extend(grid: &Grid, position: IVec3, facing: BlockFace) -> bool {
    BlockFace::ALL
        .into_iter()
        .filter(|side| *side != facing)
        .any(|side| grid.received_from(position, side, Wires::Included) > 0 || (side != BlockFace::Down && grid.wire(side.step(position)).is_some_and(|wire| wire.power > 0)))
}

pub fn evaluate(grid: &Grid, position: IVec3, fx: &mut Effects) {
    let Some(piston) = piston_at(grid, position) else {
        return;
    };
    let state = stored(grid, position).state;
    let wanted = should_extend(grid, position, piston.facing);
    let settled_wrong = (state == STATE_RETRACTED && wanted) || (state == STATE_EXTENDED && (!wanted || !has_arm(grid, position, piston)));
    if settled_wrong {
        fx.schedule(position, PISTON_DELAY);
    }
}

pub fn tick(grid: &Grid, position: IVec3, now: i64, fx: &mut Effects) {
    let Some(piston) = piston_at(grid, position) else {
        return;
    };
    let current = stored(grid, position);
    let wanted = should_extend(grid, position, piston.facing);
    match current.state {
        STATE_RETRACTED if wanted => extend(grid, position, piston, now, fx),
        STATE_EXTENDED if !has_arm(grid, position, piston) => fx.set_piston(position, at_rest(piston.sticky, false)),
        STATE_EXTENDED if !wanted => retract(grid, position, piston, now, fx),
        STATE_EXTENDING | STATE_RETRACTING if now >= current.finish_at.unwrap_or_default() => finish(position, piston, current, fx),
        STATE_EXTENDING | STATE_RETRACTING => fx.schedule(position, current.finish_at.unwrap_or_default() - now),
        _ => {}
    }
}

fn has_arm(grid: &Grid, position: IVec3, piston: Piston) -> bool {
    arm_at(grid, piston.facing.step(position)) == Some(piston)
}

pub fn base_of_arm(grid: &Grid, position: IVec3, arm: Piston) -> Option<IVec3> {
    let base = arm.facing.get_opposite().step(position);
    (piston_at(grid, base) == Some(arm)).then_some(base)
}

pub fn evaluate_arm(grid: &Grid, position: IVec3, fx: &mut Effects) {
    let Some(arm) = arm_at(grid, position) else {
        return;
    };
    if base_of_arm(grid, position, arm).is_none() {
        fx.set_block(position, grid.blocks.air());
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub moved: Vec<IVec3>,
    pub broken: Vec<IVec3>,
}

fn movable_in_place(grid: &Grid, position: IVec3, block: BlockId, pulling: bool) -> bool {
    if grid.registries.blocks.component::<BlockEntityComponent>(block).is_some_and(|entity| !entity.movable) {
        return false;
    }
    if grid.signal(position).kind == Kind::Piston && is_busy(grid, position) {
        return false;
    }
    match mobility(grid, block).movement {
        Movement::Both => true,
        Movement::Push => !pulling,
        Movement::Break | Movement::None => false,
    }
}

fn sticks_to(grid: &Grid, first: BlockId, second: BlockId) -> bool {
    let (sticky_first, sticky_second) = (mobility(grid, first).sticky, mobility(grid, second).sticky);
    (sticky_first || sticky_second) && !(sticky_first && sticky_second && first != second)
}

pub fn resolve(grid: &Grid, piston: IVec3, direction: BlockFace, seeds: &[IVec3], vacant: Option<IVec3>, pulling: bool) -> Option<Plan> {
    let mut plan = Plan::default();
    let mut work: VecDeque<IVec3> = seeds.iter().copied().collect();
    while let Some(cell) = work.pop_front() {
        if plan.moved.contains(&cell) || plan.broken.contains(&cell) || vacant == Some(cell) {
            continue;
        }
        let block = grid.block(cell)?;
        if block == grid.blocks.air() {
            continue;
        }
        if cell == piston {
            return None;
        }
        if mobility(grid, block).movement == Movement::Break && !pulling {
            plan.broken.push(cell);
            continue;
        }
        if !movable_in_place(grid, cell, block, pulling) {
            return None;
        }
        plan.moved.push(cell);
        if plan.moved.len() > PUSH_LIMIT {
            return None;
        }
        work.push_back(direction.step(cell));
        for side in BlockFace::ALL.into_iter().filter(|side| *side != direction) {
            let neighbour = side.step(cell);
            if neighbour != piston
                && let Some(other) = grid.block(neighbour)
                && other != grid.blocks.air()
                && sticks_to(grid, block, other)
                && movable_in_place(grid, neighbour, other, pulling)
            {
                work.push_back(neighbour);
            }
        }
    }
    Some(plan)
}

fn apply_plan(grid: &Grid, piston: IVec3, plan: &Plan, direction: BlockFace, expanding: bool, fx: &mut Effects) {
    for cell in &plan.broken {
        fx.break_block(*cell);
    }
    let destinations: Vec<IVec3> = plan.moved.iter().map(|cell| direction.step(*cell)).collect();
    for cell in plan.moved.iter().filter(|cell| !destinations.contains(cell)) {
        fx.set_block(*cell, grid.blocks.air());
    }
    for (cell, destination) in plan.moved.iter().zip(&destinations) {
        if let Some(block) = grid.block(*cell) {
            fx.set_moving(Moving {
                position: *destination,
                from: *cell,
                block,
                piston,
                expanding,
            });
        }
    }
}

fn motion(grid: &Grid, position: IVec3, piston: Piston, expanding: bool, plan: &Plan) -> PistonMotion {
    let direction = if expanding { piston.facing } else { piston.facing.get_opposite() };
    PistonMotion {
        piston: position,
        facing: piston.facing,
        expanding,
        sticky: piston.sticky,
        blocks: plan.moved.iter().filter_map(|cell| grid.block(*cell).map(|block| (direction.step(*cell), block))).collect(),
    }
}

fn extend(grid: &Grid, position: IVec3, piston: Piston, now: i64, fx: &mut Effects) {
    let head = piston.facing.step(position);
    let Some(plan) = resolve(grid, position, piston.facing, &[head], None, false) else {
        return;
    };
    let Some(arm) = grid.blocks.signals().arm_block(grid.signal(position), piston.facing) else {
        return;
    };
    apply_plan(grid, position, &plan, piston.facing, true, fx);
    fx.shove(motion(grid, position, piston, true, &plan));
    fx.set_block(head, arm);
    fx.set_piston(position, animating(piston.sticky, STATE_EXTENDING, STATE_EXTENDED, now + MOVE_TICKS, &plan.moved));
    fx.schedule(position, MOVE_TICKS);
    fx.sound(position, sound::PISTON_OUT, SoundData::Value(-1));
}

fn retract(grid: &Grid, position: IVec3, piston: Piston, now: i64, fx: &mut Effects) {
    let head = piston.facing.step(position);
    if grid.signal(head).kind == Kind::PistonArm {
        fx.set_block(head, grid.blocks.air());
    }
    let mut pulled = Plan::default();
    if piston.sticky {
        let seed = piston.facing.step(head);
        if let Some(plan) = resolve(grid, position, piston.facing.get_opposite(), &[seed], Some(head), true) {
            apply_plan(grid, position, &plan, piston.facing.get_opposite(), false, fx);
            pulled = plan;
        }
    }
    fx.shove(motion(grid, position, piston, false, &pulled));
    fx.set_piston(position, animating(piston.sticky, STATE_RETRACTING, STATE_RETRACTED, now + MOVE_TICKS, &pulled.moved));
    fx.schedule(position, MOVE_TICKS);
    fx.sound(position, sound::PISTON_IN, SoundData::Value(-1));
}

fn finish(position: IVec3, piston: Piston, current: PistonArm, fx: &mut Effects) {
    let direction = if current.new_state == STATE_EXTENDED { piston.facing } else { piston.facing.get_opposite() };
    for cell in &current.attached {
        fx.finish_moving(direction.step(*cell));
    }
    fx.set_piston(position, at_rest(piston.sticky, current.new_state == STATE_EXTENDED));
    fx.schedule(position, PISTON_DELAY);
}

const DEFAULT_MOBILITY: MoveableComponent = MoveableComponent {
    movement: Movement::Both,
    sticky: false,
};

fn mobility(grid: &Grid, block: BlockId) -> MoveableComponent {
    grid.registries.blocks.component::<MoveableComponent>(block).copied().unwrap_or(DEFAULT_MOBILITY)
}
