use super::component::{Component, Piston, PistonArm};
use super::effects::{Effects, Moving, PistonMotion};
use super::power::{Grid, Wires};
use super::sound;
use crate::block::component::moveable_component::Movement;
use crate::core::math::enums::block_face::BlockFace;
use crate::level::level::Level;
use glam::IVec3;
use nbtx::{Compound, Value, ValueList};
use std::collections::VecDeque;

pub const PUSH_LIMIT: usize = 12;
pub const PISTON_DELAY: i64 = 1;
pub const MOVE_TICKS: i64 = 2;
pub const PISTON_ENTITY_ID: &str = "PistonArm";
pub const MOVING_ENTITY_ID: &str = "MovingBlock";
const MOVING_ENTITY_KEY: &str = "movingEntity";

const STATE_RETRACTED: i8 = 0;
const STATE_EXTENDING: i8 = 1;
const STATE_EXTENDED: i8 = 2;
const STATE_RETRACTING: i8 = 3;

struct Animation<'a> {
    sticky: bool,
    state: i8,
    new_state: i8,
    finish_at: i64,
    attached: &'a [IVec3],
}

fn position_list(cells: &[IVec3]) -> Value {
    Value::List(ValueList::Int(cells.iter().flat_map(|cell| [cell.x, cell.y, cell.z]).collect()))
}

fn entity(position: IVec3, animation: Animation) -> Value {
    let progress = if matches!(animation.state, STATE_EXTENDED) || animation.state == STATE_RETRACTING {
        1.0
    } else {
        0.0
    };
    let mut tag = Compound::new();
    tag.insert("id".into(), Value::String(PISTON_ENTITY_ID.into()));
    tag.insert("x".into(), Value::Int(position.x));
    tag.insert("y".into(), Value::Int(position.y));
    tag.insert("z".into(), Value::Int(position.z));
    tag.insert("isMovable".into(), Value::Byte(0));
    tag.insert("Sticky".into(), Value::Byte(animation.sticky as i8));
    tag.insert("State".into(), Value::Byte(animation.state));
    tag.insert("NewState".into(), Value::Byte(animation.new_state));
    tag.insert("Progress".into(), Value::Float(progress));
    tag.insert("LastProgress".into(), Value::Float(progress));
    tag.insert("FinishAt".into(), Value::Long(animation.finish_at));
    tag.insert("AttachedBlocks".into(), position_list(animation.attached));
    tag.insert("BreakBlocks".into(), Value::List(ValueList::Int(Vec::new())));
    Value::Compound(tag)
}

fn at_rest(position: IVec3, sticky: bool, extended: bool) -> Value {
    let state = if extended { STATE_EXTENDED } else { STATE_RETRACTED };
    entity(
        position,
        Animation {
            sticky,
            state,
            new_state: state,
            finish_at: 0,
            attached: &[],
        },
    )
}

pub fn moving_entity(position: IVec3, block: i32, block_nbt: Option<Value>, carried: Option<Value>, piston: IVec3, expanding: bool) -> Value {
    let mut tag = Compound::new();
    tag.insert("id".into(), Value::String(MOVING_ENTITY_ID.into()));
    tag.insert("x".into(), Value::Int(position.x));
    tag.insert("y".into(), Value::Int(position.y));
    tag.insert("z".into(), Value::Int(position.z));
    tag.insert("isMovable".into(), Value::Byte(0));
    tag.insert("pistonPosX".into(), Value::Int(piston.x));
    tag.insert("pistonPosY".into(), Value::Int(piston.y));
    tag.insert("pistonPosZ".into(), Value::Int(piston.z));
    tag.insert("expanding".into(), Value::Byte(expanding as i8));
    tag.insert("movingBlockId".into(), Value::Int(block));
    if let Some(block_nbt) = block_nbt {
        tag.insert("movingBlock".into(), block_nbt);
    }
    if let Some(carried) = carried {
        tag.insert(MOVING_ENTITY_KEY.into(), carried);
    }
    Value::Compound(tag)
}

pub fn carry_entity(level: &mut Level, dimension: i32, position: IVec3, carried: Value) {
    if let Some(Value::Compound(tag)) = level.get_block_entity(dimension, position.x, position.y, position.z) {
        let mut tag = tag.clone();
        tag.insert(MOVING_ENTITY_KEY.into(), carried);
        level.set_block_entity(dimension, position.x, position.y, position.z, Value::Compound(tag));
    }
}

pub fn carried_entity(level: &Level, dimension: i32, position: IVec3) -> Option<Value> {
    let Some(Value::Compound(tag)) = level.get_block_entity(dimension, position.x, position.y, position.z) else {
        return None;
    };
    let Some(Value::Compound(carried)) = tag.get(MOVING_ENTITY_KEY.as_bytes()) else {
        return None;
    };
    let mut carried = carried.clone();
    carried.insert("x".into(), Value::Int(position.x));
    carried.insert("y".into(), Value::Int(position.y));
    carried.insert("z".into(), Value::Int(position.z));
    Some(Value::Compound(carried))
}

pub fn moving_block_id(level: &Level, dimension: i32, position: IVec3) -> Option<i32> {
    match level.get_block_entity(dimension, position.x, position.y, position.z) {
        Some(Value::Compound(tag)) => match tag.get("movingBlockId".as_bytes()) {
            Some(Value::Int(block)) => Some(*block),
            _ => None,
        },
        _ => None,
    }
}

struct Stored {
    state: i8,
    new_state: i8,
    finish_at: i64,
    attached: Vec<IVec3>,
}

fn stored(grid: &Grid, position: IVec3) -> Stored {
    let mut found = Stored {
        state: STATE_RETRACTED,
        new_state: STATE_RETRACTED,
        finish_at: 0,
        attached: Vec::new(),
    };
    if let Some(Value::Compound(tag)) = grid.level.get_block_entity(grid.dimension, position.x, position.y, position.z) {
        if let Some(Value::Byte(state)) = tag.get("State".as_bytes()) {
            found.state = *state;
        }
        if let Some(Value::Byte(state)) = tag.get("NewState".as_bytes()) {
            found.new_state = *state;
        }
        if let Some(Value::Long(at)) = tag.get("FinishAt".as_bytes()) {
            found.finish_at = *at;
        }
        if let Some(Value::List(ValueList::Int(cells))) = tag.get("AttachedBlocks".as_bytes()) {
            found.attached = cells.as_chunks::<3>().0.iter().map(|cell| IVec3::new(cell[0], cell[1], cell[2])).collect();
        }
    }
    found
}

pub fn is_extended(grid: &Grid, position: IVec3) -> bool {
    stored(grid, position).state == STATE_EXTENDED
}

fn is_busy(grid: &Grid, position: IVec3) -> bool {
    stored(grid, position).state != STATE_RETRACTED
}

fn should_extend(grid: &Grid, position: IVec3, facing: BlockFace) -> bool {
    BlockFace::ALL.into_iter().filter(|side| *side != facing).any(|side| {
        grid.received_from(position, side, Wires::Included) > 0 || (side != BlockFace::Down && matches!(grid.component(side.step(position)), Some(Component::Wire(wire)) if wire.power > 0))
    })
}

pub fn evaluate(grid: &Grid, position: IVec3, piston: Piston, fx: &mut Effects) {
    let state = stored(grid, position).state;
    let wanted = should_extend(grid, position, piston.facing);
    let settled_wrong = (state == STATE_RETRACTED && wanted) || (state == STATE_EXTENDED && (!wanted || !has_arm(grid, position, piston)));
    if settled_wrong {
        fx.schedule(position, PISTON_DELAY);
    }
}

pub fn tick(grid: &Grid, position: IVec3, piston: Piston, now: i64, fx: &mut Effects) {
    let current = stored(grid, position);
    let wanted = should_extend(grid, position, piston.facing);
    match current.state {
        STATE_RETRACTED if wanted => extend(grid, position, piston, now, fx),
        STATE_EXTENDED if !has_arm(grid, position, piston) => fx.store_entity(position, at_rest(position, piston.sticky, false)),
        STATE_EXTENDED if !wanted => retract(grid, position, piston, now, fx),
        STATE_EXTENDING | STATE_RETRACTING if now >= current.finish_at => finish(position, piston, current, fx),
        STATE_EXTENDING | STATE_RETRACTING => fx.schedule(position, current.finish_at - now),
        _ => {}
    }
}

fn has_arm(grid: &Grid, position: IVec3, piston: Piston) -> bool {
    matches!(grid.component(piston.facing.step(position)), Some(Component::PistonArm(arm)) if arm.facing == piston.facing && arm.sticky == piston.sticky)
}

pub fn base_of_arm(grid: &Grid, position: IVec3, arm: PistonArm) -> Option<IVec3> {
    let base = arm.facing.get_opposite().step(position);
    matches!(grid.component(base), Some(Component::Piston(piston)) if piston.facing == arm.facing && piston.sticky == arm.sticky).then_some(base)
}

pub fn evaluate_arm(grid: &Grid, position: IVec3, arm: PistonArm, fx: &mut Effects) {
    let base = arm.facing.get_opposite().step(position);
    let attached = matches!(grid.component(base), Some(Component::Piston(piston)) if piston.facing == arm.facing && piston.sticky == arm.sticky);
    if !attached {
        fx.set_block(position, grid.blocks.air());
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub moved: Vec<IVec3>,
    pub broken: Vec<IVec3>,
}

fn movable_in_place(grid: &Grid, position: IVec3, block: i32, pulling: bool) -> bool {
    if grid.level.get_block_entity(grid.dimension, position.x, position.y, position.z).is_some() && !grid.blocks.block_entity(block).is_some_and(|entity| entity.movable) {
        return false;
    }
    if matches!(grid.component(position), Some(Component::Piston(_))) && is_busy(grid, position) {
        return false;
    }
    match grid.blocks.mobility(block).movement {
        Movement::Both => true,
        Movement::Push => !pulling,
        Movement::Break | Movement::None => false,
    }
}

fn sticks_to(grid: &Grid, first: i32, second: i32) -> bool {
    let (sticky_first, sticky_second) = (grid.blocks.mobility(first).sticky, grid.blocks.mobility(second).sticky);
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
        if grid.blocks.mobility(block).movement == Movement::Break && !pulling {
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
                entity: grid.level.get_block_entity(grid.dimension, cell.x, cell.y, cell.z).cloned(),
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
    let Some(arm) = grid.blocks.id_of(Component::PistonArm(PistonArm {
        facing: piston.facing,
        sticky: piston.sticky,
    })) else {
        return;
    };
    apply_plan(grid, position, &plan, piston.facing, true, fx);
    fx.shove(motion(grid, position, piston, true, &plan));
    fx.set_block(head, arm);
    fx.store_entity(
        position,
        entity(
            position,
            Animation {
                sticky: piston.sticky,
                state: STATE_EXTENDING,
                new_state: STATE_EXTENDED,
                finish_at: now + MOVE_TICKS,
                attached: &plan.moved,
            },
        ),
    );
    fx.schedule(position, MOVE_TICKS);
    fx.sound(position, sound::PISTON_OUT, 0);
}

fn retract(grid: &Grid, position: IVec3, piston: Piston, now: i64, fx: &mut Effects) {
    let head = piston.facing.step(position);
    if matches!(grid.component(head), Some(Component::PistonArm(_))) {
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
    fx.store_entity(
        position,
        entity(
            position,
            Animation {
                sticky: piston.sticky,
                state: STATE_RETRACTING,
                new_state: STATE_RETRACTED,
                finish_at: now + MOVE_TICKS,
                attached: &pulled.moved,
            },
        ),
    );
    fx.schedule(position, MOVE_TICKS);
    fx.sound(position, sound::PISTON_IN, 0);
}

fn finish(position: IVec3, piston: Piston, current: Stored, fx: &mut Effects) {
    let direction = if current.new_state == STATE_EXTENDED { piston.facing } else { piston.facing.get_opposite() };
    for cell in &current.attached {
        fx.finish_moving(direction.step(*cell));
    }
    fx.store_entity(position, at_rest(position, piston.sticky, current.new_state == STATE_EXTENDED));
    fx.schedule(position, PISTON_DELAY);
}
