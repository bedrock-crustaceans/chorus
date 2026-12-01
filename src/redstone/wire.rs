use super::component::{Component, Connection, MAX_POWER, Wire};
use super::power::{Grid, Wires};
use crate::core::math::enums::block_face::BlockFace;
use glam::IVec3;
use rustc_hash::FxHashMap;

fn wire_at(grid: &Grid, position: IVec3) -> Option<Wire> {
    match grid.component(position) {
        Some(Component::Wire(wire)) => Some(wire),
        _ => None,
    }
}

fn is_wire(grid: &Grid, position: IVec3) -> bool {
    wire_at(grid, position).is_some()
}

fn connects_to(grid: &Grid, position: IVec3, from_wire: BlockFace) -> bool {
    match grid.component(position) {
        Some(Component::Wire(_)) => true,
        Some(Component::Repeater(repeater)) => repeater.input == from_wire || repeater.input.get_opposite() == from_wire,
        Some(Component::Observer(observer)) => observer.facing == from_wire,
        Some(Component::Piston(piston)) => piston.facing != from_wire,
        Some(
            Component::Block
            | Component::Torch(_)
            | Component::Lever(_)
            | Component::Button(_)
            | Component::Plate(_)
            | Component::Comparator(_)
            | Component::Daylight(_)
            | Component::Bell(_)
            | Component::Hook(_)
            | Component::Jukebox,
        ) => true,
        Some(
            Component::Lamp { .. }
            | Component::Door(_)
            | Component::Trapdoor(_)
            | Component::Gate(_)
            | Component::Bulb(_)
            | Component::PistonArm(_)
            | Component::NoteBlock
            | Component::Hopper(_)
            | Component::Dropper(_)
            | Component::Dispenser(_)
            | Component::Rail(_)
            | Component::Tripwire(_)
            | Component::Tnt
            | Component::Moving,
        )
        | None => false,
    }
}

fn connection(grid: &Grid, position: IVec3, side: BlockFace) -> Connection {
    let neighbour = side.step(position);
    let above_is_open = !grid.is_conductor(BlockFace::Up.step(position));
    let neighbour_conducts = grid.is_conductor(neighbour);
    if above_is_open && neighbour_conducts && is_wire(grid, BlockFace::Up.step(neighbour)) {
        return Connection::Up;
    }
    let reaches_sideways = connects_to(grid, neighbour, side);
    let reaches_down = is_wire(grid, BlockFace::Down.step(neighbour));
    if !reaches_sideways && (neighbour_conducts || !reaches_down) {
        Connection::None
    } else {
        Connection::Side
    }
}

pub fn connections(grid: &Grid, position: IVec3) -> [Connection; 4] {
    let mut connections = BlockFace::HORIZONTAL.map(|side| connection(grid, position, side));
    let [north, east, south, west] = connections.map(Connection::is_connected);
    if !(north || east || south || west) {
        return connections;
    }
    if !north && !south {
        if east && !west {
            connections[3] = Connection::Side;
        }
        if west && !east {
            connections[1] = Connection::Side;
        }
    }
    if !east && !west {
        if north && !south {
            connections[2] = Connection::Side;
        }
        if south && !north {
            connections[0] = Connection::Side;
        }
    }
    connections
}

fn adjacent_wires(grid: &Grid, position: IVec3, found: &mut Vec<(IVec3, Wire)>) {
    let above_is_open = !grid.is_conductor(BlockFace::Up.step(position));
    for side in BlockFace::HORIZONTAL {
        let neighbour = side.step(position);
        let conducts = grid.is_conductor(neighbour);
        let candidates = [
            (!conducts).then_some(neighbour),
            (conducts && above_is_open).then(|| BlockFace::Up.step(neighbour)),
            (!conducts).then(|| BlockFace::Down.step(neighbour)),
        ];
        found.extend(candidates.into_iter().flatten().filter_map(|candidate| wire_at(grid, candidate).map(|wire| (candidate, wire))));
    }
}

pub struct Solved {
    pub changes: Vec<(IVec3, Wire)>,
    pub covered: Vec<IVec3>,
}

pub fn solve(grid: &Grid, start: IVec3, refresh: bool) -> Solved {
    let Some(first) = wire_at(grid, start) else {
        return Solved {
            changes: Vec::new(),
            covered: Vec::new(),
        };
    };
    let mut order = vec![start];
    let mut wires = vec![first];
    let mut indices: FxHashMap<IVec3, usize> = FxHashMap::default();
    indices.insert(start, 0);
    let mut starts: Vec<usize> = vec![0];
    let mut edges: Vec<usize> = Vec::new();
    let mut found = Vec::with_capacity(12);
    let mut cursor = 0;
    while cursor < order.len() {
        found.clear();
        adjacent_wires(grid, order[cursor], &mut found);
        for &(neighbour, wire) in &found {
            if let Some(&index) = indices.get(&neighbour) {
                edges.push(index);
            } else {
                indices.insert(neighbour, order.len());
                edges.push(order.len());
                order.push(neighbour);
                wires.push(wire);
            }
        }
        starts.push(edges.len());
        cursor += 1;
    }

    let mut power: Vec<u8> = order.iter().map(|position| grid.received(*position, Wires::Excluded)).collect();
    let mut buckets: [Vec<usize>; MAX_POWER as usize + 1] = Default::default();
    for (index, level) in power.iter().enumerate() {
        buckets[*level as usize].push(index);
    }
    for level in (2..=MAX_POWER as usize).rev() {
        let mut current = std::mem::take(&mut buckets[level]);
        while let Some(index) = current.pop() {
            if power[index] as usize != level {
                continue;
            }
            for &next in &edges[starts[index]..starts[index + 1]] {
                if (power[next] as usize) < level - 1 {
                    power[next] = level as u8 - 1;
                    buckets[level - 1].push(next);
                }
            }
        }
    }

    let changes = order
        .iter()
        .zip(&wires)
        .zip(&power)
        .filter_map(|((position, current), level)| {
            let next = Wire {
                power: *level,
                connections: if refresh { connections(grid, *position) } else { current.connections },
            };
            (next != *current).then_some((*position, next))
        })
        .collect();
    Solved { changes, covered: order }
}
