use super::*;

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    registry
}

#[test]
fn every_wire_state_has_a_block() {
    let registry = registry();
    let table = SignalTable::from_registry(&registry, &crate::tests::vanilla_dispatch());
    let wire = table.get(registry.get_block_id(chorus_vanilla_data::block_id::REDSTONE_WIRE).unwrap());
    for power in 0..=MAX_POWER {
        for mask in 0..81u32 {
            let mut connections = [Connection::None; 4];
            for (slot, connection) in connections.iter_mut().enumerate() {
                *connection = Connection::ALL[(mask / 3u32.pow(slot as u32) % 3) as usize];
            }
            let state = WireState { power, connections };
            let block = table.wire_block(wire.family, state).expect("every wire state has a block");
            assert_eq!(table.get(block).wire, state);
        }
    }
}
