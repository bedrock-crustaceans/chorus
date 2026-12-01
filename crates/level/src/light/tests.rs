use super::*;
use crate::chunk::Chunk;
use crate::test_util::Lcg;
use glam::IVec3;
use std::sync::Arc;

const AIR: i32 = 0;
const STONE: i32 = 1;
const GLASS: i32 = 2;
const LEAVES: i32 = 3;
const WATER: i32 = 4;
const TORCH: i32 = 5;
const GLOWSTONE: i32 = 6;
const COUNT: usize = 3;
const HEIGHT: i32 = COUNT as i32 * 16;
const DIRECTIONS: [IVec3; 6] = [IVec3::NEG_Y, IVec3::Y, IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];

fn table() -> Arc<LightTable> {
    let mut table = LightTable::default();
    let props = |dampening, emission| LightProps { dampening, emission };
    table.insert(AIR, props(0, 0));
    table.insert(STONE, props(15, 0));
    table.insert(GLASS, props(0, 0));
    table.insert(LEAVES, props(1, 0));
    table.insert(WATER, props(2, 0));
    table.insert(TORCH, props(0, 14));
    table.insert(GLOWSTONE, props(15, 15));
    Arc::new(table)
}

fn random_chunk(rng: &mut Lcg, x: i32, z: i32) -> Chunk {
    let mut chunk = Chunk::new(x, z, 0, COUNT, AIR, 1);
    for lx in 0..16u8 {
        for lz in 0..16u8 {
            let ground = 10 + rng.below(12) as i32;
            for y in 0..HEIGHT {
                let roll = rng.below(100);
                let block = if y < ground {
                    match roll {
                        0..=79 => STONE,
                        80..=89 => AIR,
                        90..=93 => WATER,
                        94..=96 => GLASS,
                        97 => TORCH,
                        98 => GLOWSTONE,
                        _ => LEAVES,
                    }
                } else if y < ground + 4 && roll < 12 {
                    LEAVES
                } else if roll == 0 {
                    STONE
                } else {
                    AIR
                };
                chunk.set_block(lx, y, lz, 0, block);
            }
        }
    }
    chunk
}

fn world(seed: u64, positions: &[(i32, i32)]) -> Chunks {
    let mut rng = Lcg::new(seed);
    positions.iter().map(|&(x, z)| ((x, z), Arc::new(random_chunk(&mut rng, x, z)))).collect()
}

fn reference(chunks: &Chunks, table: &LightTable, lit: &[(i32, i32)]) -> std::collections::HashMap<IVec3, Light> {
    let props = |pos: IVec3| -> LightProps {
        let chunk = &chunks[&(pos.x >> 4, pos.z >> 4)];
        let (x, z) = ((pos.x & 15) as u8, (pos.z & 15) as u8);
        table.combined(chunk.get_block(x, pos.y, z, 0).unwrap(), chunk.get_block(x, pos.y, z, 1).unwrap())
    };
    let cells: Vec<IVec3> = lit
        .iter()
        .flat_map(|&(cx, cz)| (0..16).flat_map(move |x| (0..16).flat_map(move |z| (0..HEIGHT).map(move |y| IVec3::new(cx * 16 + x, y, cz * 16 + z)))))
        .collect();
    let mut values: std::collections::HashMap<IVec3, Light> = cells.iter().map(|&pos| (pos, Light::default())).collect();
    loop {
        let mut changed = false;
        for &pos in &cells {
            let own = props(pos);
            let mut light = Light { sky: 0, block: own.emission };
            for direction in DIRECTIONS {
                let from = pos - direction;
                let neighbour = if from.y >= HEIGHT {
                    Light { sky: MAX_LIGHT, block: 0 }
                } else if let Some(value) = values.get(&from) {
                    *value
                } else {
                    continue;
                };
                light.sky = light.sky.max(step(neighbour.sky, own, LightLayer::Sky, direction));
                light.block = light.block.max(step(neighbour.block, own, LightLayer::Block, direction));
            }
            if values[&pos] != light {
                values.insert(pos, light);
                changed = true;
            }
        }
        if !changed {
            return values;
        }
    }
}

fn assert_matches(engine: &LightEngine, chunks: &Chunks, table: &LightTable, lit: &[(i32, i32)], context: &str) {
    let expected = reference(chunks, table, lit);
    let mut wrong = 0;
    let mut first = None;
    for (pos, light) in &expected {
        let actual = engine.light(*pos).expect("lit");
        if actual != *light {
            wrong += 1;
            first.get_or_insert((*pos, *light, actual));
        }
    }
    assert_eq!(wrong, 0, "{context}: {wrong} cells differ, first (pos, expected, actual) {first:?}");
}

fn engine() -> LightEngine {
    LightEngine::new(table(), true, 0, HEIGHT)
}

#[test]
fn initial_lighting_matches_a_full_relaxation() {
    let positions = [(0, 0), (1, 0), (0, 1), (1, 1)];
    let chunks = world(7, &positions);
    let mut engine = engine();
    for position in positions {
        engine.queue_chunk(position);
    }
    engine.light_pending(&chunks, None);
    assert_matches(&engine, &chunks, &table(), &positions, "all four");
}

#[test]
fn chunks_lit_one_at_a_time_match_lighting_them_together() {
    let positions = [(0, 0), (1, 0), (1, 1), (0, 1)];
    let chunks = world(11, &positions);
    let mut engine = engine();
    for (index, position) in positions.iter().enumerate() {
        engine.queue_chunk(*position);
        engine.light_pending(&chunks, None);
        assert_matches(&engine, &chunks, &table(), &positions[..=index], &format!("after {}", index + 1));
    }
}

#[test]
fn block_changes_match_a_full_relaxation() {
    let positions = [(0, 0), (1, 0)];
    let mut chunks = world(23, &positions);
    let mut engine = engine();
    for position in positions {
        engine.queue_chunk(position);
    }
    engine.light_pending(&chunks, None);
    let mut rng = Lcg::new(99);
    let palette = [AIR, STONE, GLASS, LEAVES, WATER, TORCH, GLOWSTONE];
    for round in 0..12 {
        for _ in 0..1 + round % 4 {
            let pos = IVec3::new(rng.below(32) as i32, rng.below(HEIGHT as u32) as i32, rng.below(16) as i32);
            let block = palette[rng.below(palette.len() as u32) as usize];
            let chunk = chunks.get_mut(&(pos.x >> 4, pos.z >> 4)).unwrap();
            Arc::make_mut(chunk).set_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, 0, block);
            engine.block_changed(pos);
        }
        engine.apply_changes(&chunks);
        assert_matches(&engine, &chunks, &table(), &positions, &format!("round {round}"));
    }
}

#[test]
fn opening_and_closing_a_shaft_relights_the_column() {
    let positions = [(0, 0)];
    let mut chunk = Chunk::new(0, 0, 0, COUNT, AIR, 1);
    for x in 0..16u8 {
        for z in 0..16u8 {
            for y in 0..30 {
                chunk.set_block(x, y, z, 0, STONE);
            }
        }
    }
    for y in 5..30 {
        chunk.set_block(8, y, 8, 0, AIR);
    }
    chunk.set_block(8, 29, 8, 0, STONE);
    let mut chunks: Chunks = [((0, 0), Arc::new(chunk))].into_iter().collect();
    let mut engine = engine();
    engine.queue_chunk((0, 0));
    engine.light_pending(&chunks, None);
    assert_eq!(engine.light(IVec3::new(8, 5, 8)).unwrap().sky, 0);

    Arc::make_mut(chunks.get_mut(&(0, 0)).unwrap()).set_block(8, 29, 8, 0, AIR);
    engine.block_changed(IVec3::new(8, 29, 8));
    engine.apply_changes(&chunks);
    assert_eq!(engine.light(IVec3::new(8, 5, 8)).unwrap().sky, MAX_LIGHT);
    assert_matches(&engine, &chunks, &table(), &positions, "opened");

    Arc::make_mut(chunks.get_mut(&(0, 0)).unwrap()).set_block(8, 29, 8, 0, STONE);
    engine.block_changed(IVec3::new(8, 29, 8));
    engine.apply_changes(&chunks);
    assert_eq!(engine.light(IVec3::new(8, 5, 8)).unwrap().sky, 0);
    assert_matches(&engine, &chunks, &table(), &positions, "closed");
}

#[test]
fn open_sky_and_solid_rock_stay_unallocated() {
    let mut chunk = Chunk::new(0, 0, 0, COUNT, AIR, 1);
    for x in 0..16u8 {
        for z in 0..16u8 {
            for y in 0..16 {
                chunk.set_block(x, y, z, 0, STONE);
            }
        }
    }
    let chunks: Chunks = [((0, 0), Arc::new(chunk))].into_iter().collect();
    let mut engine = engine();
    engine.queue_chunk((0, 0));
    engine.light_pending(&chunks, None);
    assert_eq!(engine.allocated_bytes(), 0);
}
