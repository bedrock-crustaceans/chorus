use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::rail_component::RailComponent;
use crate::state::block_state::BlockState;
use glam::IVec3;

const NORTH_SOUTH: i32 = 0;
const EAST_WEST: i32 = 1;
const RAISED_EAST: i32 = 2;
const RAISED_WEST: i32 = 3;
const RAISED_NORTH: i32 = 4;
const RAISED_SOUTH: i32 = 5;
const SOUTH_EAST: i32 = 6;
const SOUTH_WEST: i32 = 7;
const NORTH_WEST: i32 = 8;
const NORTH_EAST: i32 = 9;

const CURVES_BY_PRIORITY: [(i32, IVec3, IVec3); 4] = [
    (SOUTH_EAST, IVec3::Z, IVec3::X),
    (SOUTH_WEST, IVec3::Z, IVec3::NEG_X),
    (NORTH_EAST, IVec3::NEG_Z, IVec3::X),
    (NORTH_WEST, IVec3::NEG_Z, IVec3::NEG_X),
];
const SIDES: [IVec3; 4] = [IVec3::NEG_Z, IVec3::Z, IVec3::NEG_X, IVec3::X];

fn ends(direction: i32) -> [IVec3; 2] {
    match direction {
        EAST_WEST => [IVec3::NEG_X, IVec3::X],
        RAISED_EAST => [IVec3::NEG_X, IVec3::X + IVec3::Y],
        RAISED_WEST => [IVec3::NEG_X + IVec3::Y, IVec3::X],
        RAISED_NORTH => [IVec3::NEG_Z + IVec3::Y, IVec3::Z],
        RAISED_SOUTH => [IVec3::NEG_Z, IVec3::Z + IVec3::Y],
        SOUTH_EAST => [IVec3::X, IVec3::Z],
        SOUTH_WEST => [IVec3::NEG_X, IVec3::Z],
        NORTH_WEST => [IVec3::NEG_X, IVec3::NEG_Z],
        NORTH_EAST => [IVec3::X, IVec3::NEG_Z],
        _ => [IVec3::NEG_Z, IVec3::Z],
    }
}

fn same_column(a: IVec3, b: IVec3) -> bool {
    a.x == b.x && a.z == b.z
}

struct Rail<'a> {
    cell: IVec3,
    block: BlockId,
    component: &'a RailComponent,
    links: Vec<IVec3>,
}

impl Rail<'_> {
    fn links_to(&self, cell: IVec3) -> bool {
        self.links.iter().any(|link| same_column(*link, cell))
    }
}

struct Track<'a, F> {
    registry: &'a BlockRegistry,
    block_at: F,
    laid: Vec<(IVec3, BlockId)>,
}

impl<'a, F: Fn(IVec3) -> Option<BlockId>> Track<'a, F> {
    fn block(&self, cell: IVec3) -> Option<BlockId> {
        let laid = self.laid.iter().find(|(laid, _)| *laid == cell);
        laid.map_or_else(|| (self.block_at)(cell), |(_, block)| Some(*block))
    }

    fn is_rail(&self, cell: IVec3) -> bool {
        self.block(cell).is_some_and(|block| self.registry.has_component::<RailComponent>(block))
    }

    fn rail(&self, cell: IVec3) -> Option<Rail<'a>> {
        let block = self.block(cell)?;
        let component = self.registry.component::<RailComponent>(block)?;
        let Some(BlockState::Int(direction)) = self.registry.get_permutation(block)?.get_state_value(&component.direction) else {
            return None;
        };
        Some(Rail {
            cell,
            block,
            component,
            links: ends(*direction).map(|end| cell + end).to_vec(),
        })
    }

    fn rail_near(&self, cell: IVec3) -> Option<Rail<'a>> {
        [cell, cell + IVec3::Y, cell - IVec3::Y].into_iter().find_map(|cell| self.rail(cell))
    }

    fn joined_rail_near(&self, cell: IVec3) -> Option<Rail<'a>> {
        let mut rail = self.rail_near(cell)?;
        rail.links = rail
            .links
            .iter()
            .filter_map(|link| self.rail_near(*link))
            .filter(|other| other.links_to(rail.cell))
            .map(|other| other.cell)
            .collect();
        Some(rail)
    }

    fn open_to(&self, cell: IVec3, side: IVec3) -> bool {
        self.joined_rail_near(cell + side).is_some_and(|other| other.links_to(cell) || other.links.len() != 2)
    }

    fn sloped(&self, cell: IVec3, direction: i32) -> i32 {
        let rises = |side: IVec3| self.is_rail(cell + side + IVec3::Y);
        match direction {
            NORTH_SOUTH if rises(IVec3::Z) => RAISED_SOUTH,
            NORTH_SOUTH if rises(IVec3::NEG_Z) => RAISED_NORTH,
            EAST_WEST if rises(IVec3::NEG_X) => RAISED_WEST,
            EAST_WEST if rises(IVec3::X) => RAISED_EAST,
            other => other,
        }
    }

    fn write(&mut self, rail: &Rail, direction: i32) {
        let Some(block) = self.registry.with_state(rail.block, &rail.component.direction, BlockState::Int(direction)) else {
            return;
        };
        match self.laid.iter_mut().find(|(laid, _)| *laid == rail.cell) {
            Some(slot) => slot.1 = block,
            None => self.laid.push((rail.cell, block)),
        }
    }

    fn join(&mut self, mut rail: Rail, to: IVec3) {
        rail.links.push(to);
        let links = |side: IVec3| rail.links_to(rail.cell + side);
        let direction = only_direction(rail.component, links).or_else(|| straight(links)).unwrap_or(NORTH_SOUTH);
        let direction = self.sloped(rail.cell, direction);
        self.write(&rail, direction);
    }
}

fn straight(open: impl Fn(IVec3) -> bool) -> Option<i32> {
    if open(IVec3::NEG_X) || open(IVec3::X) {
        Some(EAST_WEST)
    } else if open(IVec3::NEG_Z) || open(IVec3::Z) {
        Some(NORTH_SOUTH)
    } else {
        None
    }
}

fn only_direction(component: &RailComponent, open: impl Fn(IVec3) -> bool) -> Option<i32> {
    let [north, south, west, east] = SIDES.map(&open);
    match (north || south, west || east) {
        (true, false) => Some(NORTH_SOUTH),
        (false, true) => Some(EAST_WEST),
        (true, true) if component.curves && north != south && west != east => CURVES_BY_PRIORITY.iter().find(|(_, along, across)| open(*along) && open(*across)).map(|(curve, ..)| *curve),
        _ => None,
    }
}

fn busy_direction(component: &RailComponent, powered: bool, open: impl Fn(IVec3) -> bool) -> Option<i32> {
    let fits = |(_, along, across): &&(i32, IVec3, IVec3)| component.curves && open(*along) && open(*across);
    let curve = if powered {
        CURVES_BY_PRIORITY.iter().rev().find(fits)
    } else {
        CURVES_BY_PRIORITY.iter().find(fits)
    };
    curve.map(|(curve, ..)| *curve).or_else(|| straight(&open))
}

pub fn lay(registry: &BlockRegistry, block: BlockId, position: IVec3, powered: bool, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Vec<(IVec3, BlockId)> {
    let mut track = Track {
        registry,
        block_at,
        laid: vec![(position, block)],
    };
    let Some(rail) = track.rail(position) else {
        return track.laid;
    };
    let open = SIDES.map(|side| track.open_to(position, side));
    let is_open = |side: IVec3| SIDES.iter().zip(open).any(|(candidate, open)| *candidate == side && open);
    if let Some(direction) = only_direction(rail.component, is_open).or_else(|| busy_direction(rail.component, powered, is_open)) {
        let direction = track.sloped(position, direction);
        track.write(&rail, direction);
    }
    let links = track.rail(position).map(|rail| rail.links).unwrap_or_default();
    for link in links {
        if let Some(other) = track.joined_rail_near(link)
            && (other.links_to(position) || other.links.len() != 2)
        {
            track.join(other, position);
        }
    }
    track.laid
}

pub fn is_junction(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> bool {
    let track = Track {
        registry,
        block_at,
        laid: vec![(position, block)],
    };
    SIDES.iter().filter(|side| track.rail_near(position + **side).is_some()).count() == 3
}
