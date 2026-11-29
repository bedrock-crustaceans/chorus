use super::component::{Component, Observer};
use super::tests::{Sim, at, floor_torch, lever_on_floor, wire};
use crate::block::block_id;
use crate::core::math::enums::block_face::BlockFace;
use std::time::Instant;

const ROWS: i32 = 8;
const ITERATIONS: u32 = 3000;

fn build_wire_rows(sim: &mut Sim) {
    for row in 0..ROWS {
        let z = row * 2;
        sim.place_component(at(0, z), lever_on_floor(false));
        for x in 1..=14 {
            sim.place_component(at(x, z), wire(0));
        }
        sim.place(at(15, z), block_id::REDSTONE_LAMP);
    }
    sim.settle();
}

fn build_torch_rows(sim: &mut Sim) {
    for row in 0..ROWS {
        let z = row * 2;
        sim.place_component(at(0, z), lever_on_floor(false));
        for x in 1..=14 {
            if x % 2 == 1 {
                sim.place(at(x, z), block_id::STONE);
            } else {
                sim.place_component(at(x, z), floor_torch(true));
            }
        }
    }
    sim.settle();
}

fn measure(name: &str, build: fn(&mut Sim)) {
    let mut sim = Sim::new();
    build(&mut sim);
    let started = Instant::now();
    for _ in 0..ITERATIONS {
        for row in 0..ROWS {
            sim.use_block(at(0, row * 2));
        }
    }
    let per_iteration = started.elapsed().as_micros() as f64 / ITERATIONS as f64;
    println!("{name}: {per_iteration:.1} us per iteration of {ROWS} rows");
}

#[test]
#[ignore]
fn throughput() {
    measure("wire rows", build_wire_rows);
    measure("torch rows", build_torch_rows);
}

#[test]
#[ignore]
fn primitives() {
    let mut sim = Sim::new();
    let a = sim.blocks.id_of(super::component::Component::Block).unwrap();
    let b = sim.blocks.air();
    let n = 2_000_000u32;
    let started = Instant::now();
    let mut sum = 0i64;
    for i in 0..n {
        let x = (i % 16) as i32;
        sum += sim.level.get_block(0, x, 4, 3, 0).unwrap_or(0) as i64;
    }
    println!("get_block {:.1} ns ({sum})", started.elapsed().as_nanos() as f64 / n as f64);
    sim.level.dimension_mut(0).unwrap().set_block(5, 6, 5, 0, a);
    sim.level.dimension_mut(0).unwrap().set_block(6, 6, 5, 0, b + 1);
    let started = Instant::now();
    for i in 0..n {
        let block = if i % 2 == 0 { a } else { b };
        sim.level.dimension_mut(0).unwrap().set_block(2, 6, 2, 0, block);
    }
    println!("set_block {:.1} ns", started.elapsed().as_nanos() as f64 / n as f64);
    let started = Instant::now();
    for _ in 0..n {
        sim.level.get_block_entity(0, 3, 4, 3);
    }
    println!("get_block_entity {:.1} ns", started.elapsed().as_nanos() as f64 / n as f64);
}

#[test]
#[ignore]
fn observer_clocks() {
    let mut sim = Sim::new();
    for z in (0..16).step_by(2) {
        for x in (0..16).step_by(4) {
            sim.place_component(
                at(x, z),
                Component::Observer(Observer {
                    facing: BlockFace::East,
                    powered: false,
                }),
            );
            sim.place_component(
                at(x + 1, z),
                Component::Observer(Observer {
                    facing: BlockFace::West,
                    powered: false,
                }),
            );
        }
    }
    let mut pulses = 0;
    for _ in 0..40 {
        sim.run(1);
        if matches!(sim.component(at(0, 0)), Some(Component::Observer(Observer { powered: true, .. }))) {
            pulses += 1;
        }
    }
    assert!(pulses > 5, "{pulses}");
    let ticks = 2000;
    let started = Instant::now();
    sim.run(ticks);
    println!("observer clocks: {:.1} us per tick for 32 clocks", started.elapsed().as_micros() as f64 / ticks as f64);
}
