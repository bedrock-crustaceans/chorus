use super::*;

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    registry
}

#[test]
fn every_wire_state_has_a_block() {
    let registry = registry();
    let table = SignalTable::from_registry(&registry, &crate::vanilla::reactions());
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

fn fnv(hash: &mut u64, text: &str) {
    for byte in text.bytes() {
        *hash ^= byte as u64;
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

fn digest(registry: &BlockRegistry, table: &SignalTable) -> u64 {
    let name = |block: Option<BlockId>| {
        block
            .and_then(|block| registry.get_permutation(block))
            .map_or_else(|| "-".to_owned(), |permutation| format!("{}#{}", permutation.get_identifier(), permutation.get_index()))
    };
    let mut permutations: Vec<_> = registry.permutations().collect();
    permutations.sort_unstable_by(|first, second| (first.get_identifier(), first.get_index()).cmp(&(second.get_identifier(), second.get_index())));
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for permutation in permutations {
        let block = BlockId(permutation.get_hash());
        let signal = table.get(block);
        let switched = if signal.is_participant() { name(table.with_active(block, !signal.active)) } else { String::new() };
        fnv(
            &mut hash,
            &format!(
                "{}#{} {:?} {:?} {:?} {} {} {:?} {:?} {} {} {} {} {} {} {} {:?} {} {} {}\n",
                permutation.get_identifier(),
                permutation.get_index(),
                signal.kind,
                signal.weak,
                signal.strong,
                signal.stored,
                signal.wire_mask,
                signal.facing,
                crate::block::support::attached_side(registry, block).filter(|_| signal.kind != Kind::Inert),
                signal.conducts,
                signal.notifies,
                signal.diode,
                signal.observes,
                signal.active,
                signal.sticky,
                signal.level,
                (signal.wire.power, signal.wire.connections),
                signal.contact.is_some(),
                table.reaction_key(signal).unwrap_or("-"),
                switched,
            ),
        );
    }
    hash
}

#[test]
fn the_vanilla_signal_table_stays_as_compiled() {
    let registry = registry();
    let table = SignalTable::from_registry(&registry, &crate::vanilla::reactions());
    assert_eq!(digest(&registry, &table), 0xb73d_92d7_0dee_989b);
}
