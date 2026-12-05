mod common;

use chorus_block::BlockId;
use chorus_level::generator::dimension::Dimension;
use chorus_worldgen::shared::hash::{FNV_OFFSET_BASIS, fnv1a_mix};

const TICKS: usize = 300;

fn digest(dimension: &Dimension, order: &[(i32, i32)], min_y: i32, height: i32) -> u64 {
    let mut total = FNV_OFFSET_BASIS;
    for &(chunk_x, chunk_z) in order {
        let chunk = dimension.get_chunk(chunk_x, chunk_z).expect("generated");
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in min_y..min_y + height {
                    for layer in 0..2 {
                        let block = chunk.get_block(x, y, z, layer).expect("inside the height range");
                        total = fnv1a_mix(total, block as u32 as u64);
                    }
                }
            }
        }
    }
    total
}

fn settle(mut dimension: Dimension, registry: &chorus_block::block_registry::BlockRegistry, order: &[(i32, i32)], min_y: i32, height: i32) -> (u64, u64, usize) {
    let before = digest(&dimension, order, min_y, height);
    dimension.run_ticks(registry, TICKS);
    (before, digest(&dimension, order, min_y, height), dimension.pending_ticks())
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_worldgen --test ticking -- --ignored --nocapture"]
fn pruning_overworld_ticks_does_not_change_the_settled_world() {
    let registry = common::registry();
    let order = common::positions();
    let pruned = settle(common::generate_with(0, &order, &registry, true), &registry, &order, -64, 384);
    let raw = settle(common::generate_with(0, &order, &registry, false), &registry, &order, -64, 384);
    println!("TICKDIGEST overworld pruned {pruned:x?} unpruned {raw:x?}");
    assert_eq!(pruned.0, raw.0);
    assert_ne!(pruned.0, pruned.1);
    assert_eq!(pruned.1, raw.1);
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_worldgen --test ticking -- --ignored --nocapture"]
fn pruning_nether_ticks_does_not_change_the_settled_world() {
    let registry = common::registry();
    let order = [(9, -10), (30, -8), (0, -13), (10, -8), (-4, -4), (0, 0), (-40, -4), (-12, -28), (12, 12), (-25, 18)];
    let pruned = settle(common::nether::generated_with(&registry, &order, true), &registry, &order, 0, 128);
    let raw = settle(common::nether::generated_with(&registry, &order, false), &registry, &order, 0, 128);
    println!("TICKDIGEST nether pruned {pruned:x?} unpruned {raw:x?}");
    assert_eq!(pruned.0, raw.0);
    assert_ne!(pruned.0, pruned.1);
    assert_eq!(pruned.1, raw.1);
}

#[test]
#[ignore]
fn where_pruning_differs() {
    let registry = common::registry();
    let order = common::positions();
    let mut a = common::generate_with(0, &order, &registry, true);
    let mut b = common::generate_with(0, &order, &registry, false);
    a.run_ticks(&registry, TICKS);
    b.run_ticks(&registry, TICKS);
    let name = |id: i32| registry.get_permutation(BlockId(id)).map(|p| p.get_identifier().to_string()).unwrap_or_default();
    let mut shown = 0;
    let mut total = 0;
    let mut kinds: std::collections::BTreeMap<(String, String), usize> = Default::default();
    for &(cx, cz) in &order {
        for x in 0..16u8 {
            for z in 0..16u8 {
                for (y, layer) in (-64..320).flat_map(|y| [(y, 0), (y, 1)]) {
                    let (pa, pb) = (
                        a.get_chunk(cx, cz).unwrap().get_block(x, y, z, layer).unwrap(),
                        b.get_chunk(cx, cz).unwrap().get_block(x, y, z, layer).unwrap(),
                    );
                    if pa != pb {
                        total += 1;
                        *kinds.entry((name(pa), name(pb))).or_default() += 1;
                        if shown < 12 {
                            shown += 1;
                            println!("PRUNEDIFF chunk ({cx},{cz}) local ({x},{y},{z}) layer {layer} pruned {} unpruned {}", name(pa), name(pb));
                        }
                    }
                }
            }
        }
    }
    println!("PRUNEDIFF total {total} kinds {kinds:?}");
}
