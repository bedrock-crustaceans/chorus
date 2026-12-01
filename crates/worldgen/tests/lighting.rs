mod common;

use chorus_level::light::LightTable;
use common::{generate, registry};
use std::sync::Arc;
use std::time::Instant;

#[test]
#[ignore = "run with: cargo test --release -p chorus_worldgen --test lighting -- --ignored --nocapture"]
fn lighting_cost_per_overworld_chunk() {
    let registry = registry();
    let order: Vec<(i32, i32)> = (-6..6).flat_map(|x| (-6..6).map(move |z| (x, z))).collect();
    let mut dimension = generate(0, &order, &registry);
    let table = Arc::new(LightTable::from_registry(&registry));
    dimension.set_light_table(table);
    let start = Instant::now();
    let lit = dimension.update_light(None);
    let elapsed = start.elapsed();
    println!(
        "lit {lit} chunks in {elapsed:?} ({:?} per chunk), {} KiB of light arrays ({} KiB per chunk)",
        elapsed / lit.max(1) as u32,
        dimension.light_memory() / 1024,
        dimension.light_memory() / 1024 / lit.max(1)
    );
    assert!(lit >= order.len());
}
