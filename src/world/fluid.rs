use crate::block::block_id;
use crate::block::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::block::component::fluid_component::{FluidComponent, FluidType};
use crate::block::state::block_state::BlockState;
use crate::registry::block_registry::BlockRegistry;
use crate::world::behavior::{BlockBehavior, BlockContext};
use crate::world::block::is_replaceable;
use glam::IVec3;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

pub const FALLING_DEPTH: u8 = 8;
const FULL_AMOUNT: i32 = 8;
const HORIZONTAL: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
const NO_SLOPE: i32 = 1000;
const LIQUID_DEPTH_STATE: &str = "liquid_depth";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    pub const fn tick_delay(self) -> i64 {
        match self {
            Self::Water => 5,
            Self::Lava => 30,
        }
    }

    pub const fn decay(self) -> i32 {
        match self {
            Self::Water => 1,
            Self::Lava => 2,
        }
    }

    pub const fn slope_distance(self) -> i32 {
        match self {
            Self::Water => 4,
            Self::Lava => 2,
        }
    }

    pub const fn makes_infinite_sources(self) -> bool {
        matches!(self, Self::Water)
    }

    pub const fn still_identifier(self) -> &'static str {
        match self {
            Self::Water => block_id::WATER,
            Self::Lava => block_id::LAVA,
        }
    }

    pub const fn flowing_identifier(self) -> &'static str {
        match self {
            Self::Water => block_id::FLOWING_WATER,
            Self::Lava => block_id::FLOWING_LAVA,
        }
    }

    pub const fn from_type(kind: FluidType) -> Self {
        match kind {
            FluidType::Water => Self::Water,
            FluidType::Lava => Self::Lava,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fluid {
    pub kind: FluidKind,
    pub depth: u8,
}

impl Fluid {
    pub const fn source(kind: FluidKind) -> Self {
        Self { kind, depth: 0 }
    }

    pub const fn falling(kind: FluidKind) -> Self {
        Self { kind, depth: FALLING_DEPTH }
    }

    pub const fn is_source(&self) -> bool {
        self.depth == 0
    }

    pub const fn is_falling(&self) -> bool {
        self.depth >= FALLING_DEPTH
    }

    pub const fn amount(&self) -> i32 {
        if self.depth == 0 || self.is_falling() { FULL_AMOUNT } else { FULL_AMOUNT - self.depth as i32 }
    }

    fn with_amount(kind: FluidKind, amount: i32) -> Self {
        Self {
            kind,
            depth: (FULL_AMOUNT - amount) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Open,
    Solid,
    Fluid(Fluid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Obsidian,
    Cobblestone,
    Stone,
}

impl Product {
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Obsidian => block_id::OBSIDIAN,
            Self::Cobblestone => block_id::COBBLESTONE,
            Self::Stone => block_id::STONE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Fluid(Fluid),
    Block(Product),
    Air,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub position: IVec3,
    pub outcome: Outcome,
}

pub trait FluidWorld {
    fn cell(&self, position: IVec3) -> Cell;
}

fn passable(kind: FluidKind, cell: Cell) -> bool {
    match cell {
        Cell::Open => true,
        Cell::Solid => false,
        Cell::Fluid(fluid) => fluid.kind == kind && !fluid.is_source(),
    }
}

fn is_hole(kind: FluidKind, cell: Cell) -> bool {
    match cell {
        Cell::Open => true,
        Cell::Solid => false,
        Cell::Fluid(fluid) => fluid.kind == kind,
    }
}

fn slope_distance(world: &impl FluidWorld, start: IVec3, origin: IVec3, kind: FluidKind) -> i32 {
    let mut visited = HashSet::from([origin, start]);
    let mut frontier = vec![start];
    for distance in 1..=kind.slope_distance() {
        let mut next_frontier = Vec::new();
        for position in frontier {
            for direction in HORIZONTAL {
                let next = position + direction;
                if visited.contains(&next) || !passable(kind, world.cell(next)) {
                    continue;
                }
                if is_hole(kind, world.cell(next + IVec3::NEG_Y)) {
                    return distance;
                }
                visited.insert(next);
                next_frontier.push(next);
            }
        }
        if next_frontier.is_empty() {
            break;
        }
        frontier = next_frontier;
    }
    NO_SLOPE
}

fn spread_directions(world: &impl FluidWorld, position: IVec3, kind: FluidKind) -> Vec<IVec3> {
    let mut best = NO_SLOPE + 1;
    let mut directions = Vec::new();
    for direction in HORIZONTAL {
        let next = position + direction;
        if !passable(kind, world.cell(next)) {
            continue;
        }
        let distance = if is_hole(kind, world.cell(next + IVec3::NEG_Y)) {
            0
        } else {
            slope_distance(world, next, position, kind)
        };
        if distance < best {
            best = distance;
            directions.clear();
        }
        if distance <= best {
            directions.push(direction);
        }
    }
    directions
}

fn flow_into(kind: FluidKind, target: Fluid, cell: Cell) -> Option<Outcome> {
    match cell {
        Cell::Open => Some(Outcome::Fluid(target)),
        Cell::Solid => None,
        Cell::Fluid(existing) if existing.kind == kind => (!existing.is_source() && existing.amount() < target.amount()).then_some(Outcome::Fluid(target)),
        Cell::Fluid(existing) => Some(Outcome::Block(match kind {
            FluidKind::Lava => Product::Stone,
            FluidKind::Water if existing.is_source() => Product::Obsidian,
            FluidKind::Water => Product::Cobblestone,
        })),
    }
}

fn settled(world: &impl FluidWorld, position: IVec3, kind: FluidKind) -> Option<Fluid> {
    if matches!(world.cell(position + IVec3::Y), Cell::Fluid(above) if above.kind == kind) {
        return Some(Fluid::falling(kind));
    }
    let mut strongest = 0;
    let mut sources = 0;
    for direction in HORIZONTAL {
        if let Cell::Fluid(neighbor) = world.cell(position + direction)
            && neighbor.kind == kind
        {
            sources += neighbor.is_source() as i32;
            strongest = strongest.max(neighbor.amount() - kind.decay());
        }
    }
    let supported = match world.cell(position + IVec3::NEG_Y) {
        Cell::Solid => true,
        Cell::Fluid(below) => below.kind == kind && below.is_source(),
        Cell::Open => false,
    };
    if kind.makes_infinite_sources() && sources >= 2 && supported {
        return Some(Fluid::source(kind));
    }
    (strongest > 0).then(|| Fluid::with_amount(kind, strongest))
}

fn solidified(world: &impl FluidWorld, position: IVec3, fluid: Fluid) -> Option<Product> {
    if fluid.kind != FluidKind::Lava {
        return None;
    }
    let touches_water = [IVec3::Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
        .into_iter()
        .any(|offset| matches!(world.cell(position + offset), Cell::Fluid(neighbor) if neighbor.kind == FluidKind::Water));
    touches_water.then_some(if fluid.is_source() { Product::Obsidian } else { Product::Cobblestone })
}

fn spread(world: &impl FluidWorld, position: IVec3, fluid: Fluid, changes: &mut Vec<Change>) {
    let kind = fluid.kind;
    let below = position + IVec3::NEG_Y;
    let below_cell = world.cell(below);
    if let Some(outcome) = flow_into(kind, Fluid::falling(kind), below_cell) {
        changes.push(Change { position: below, outcome });
    }
    if !fluid.is_source() && is_hole(kind, below_cell) {
        return;
    }
    let amount = fluid.amount() - kind.decay();
    if amount <= 0 {
        return;
    }
    let target = Fluid::with_amount(kind, amount);
    for direction in spread_directions(world, position, kind) {
        let next = position + direction;
        if let Some(outcome) = flow_into(kind, target, world.cell(next)) {
            changes.push(Change { position: next, outcome });
        }
    }
}

struct Memo<'a, W> {
    inner: &'a W,
    cells: RefCell<HashMap<IVec3, Cell>>,
}

impl<W: FluidWorld> FluidWorld for Memo<'_, W> {
    fn cell(&self, position: IVec3) -> Cell {
        if let Some(cell) = self.cells.borrow().get(&position) {
            return *cell;
        }
        let cell = self.inner.cell(position);
        self.cells.borrow_mut().insert(position, cell);
        cell
    }
}

pub fn step(world: &impl FluidWorld, position: IVec3) -> Vec<Change> {
    let memo = Memo {
        inner: world,
        cells: RefCell::new(HashMap::new()),
    };
    step_memoized(&memo, position)
}

fn step_memoized(world: &impl FluidWorld, position: IVec3) -> Vec<Change> {
    let Cell::Fluid(current) = world.cell(position) else {
        return Vec::new();
    };
    if let Some(product) = solidified(world, position, current) {
        return vec![Change {
            position,
            outcome: Outcome::Block(product),
        }];
    }
    let mut changes = Vec::new();
    let mut state = current;
    if !current.is_source() {
        let Some(next) = settled(world, position, current.kind) else {
            return vec![Change { position, outcome: Outcome::Air }];
        };
        if next != current {
            changes.push(Change {
                position,
                outcome: Outcome::Fluid(next),
            });
        }
        state = next;
    }
    spread(world, position, state, &mut changes);
    changes
}

pub fn fluid_at(registry: &BlockRegistry, block: i32) -> Option<Fluid> {
    let kind = FluidKind::from_type(registry.component::<FluidComponent>(block)?.kind);
    let permutation = registry.get_permutation(block)?;
    let depth = match permutation.get_state_value(LIQUID_DEPTH_STATE) {
        Some(BlockState::Int(depth)) => (*depth).clamp(0, 15) as u8,
        _ => 0,
    };
    Some(Fluid { kind, depth })
}

pub fn fluid_block_id(registry: &BlockRegistry, fluid: Fluid) -> Option<i32> {
    let identifier = if fluid.is_source() { fluid.kind.still_identifier() } else { fluid.kind.flowing_identifier() };
    registry.get_block_id_with_states(identifier, &[(LIQUID_DEPTH_STATE, BlockState::Int(fluid.depth as i32))])
}

pub fn classify(registry: &BlockRegistry, block: i32) -> Cell {
    if let Some(fluid) = fluid_at(registry, block) {
        return Cell::Fluid(fluid);
    }
    let Some(permutation) = registry.get_permutation(block) else {
        return Cell::Solid;
    };
    let identifier = permutation.get_identifier();
    let is_plant = registry
        .component::<BlockMechanicComponent>(block)
        .is_some_and(|component| component.mechanic == BlockMechanic::SupportedPlant);
    if identifier == block_id::AIR || is_plant || is_replaceable(registry, block) {
        Cell::Open
    } else {
        Cell::Solid
    }
}

struct ContextWorld<'a, 'b> {
    context: &'b BlockContext<'a>,
    unloaded: RefCell<HashSet<IVec3>>,
}

impl FluidWorld for ContextWorld<'_, '_> {
    fn cell(&self, position: IVec3) -> Cell {
        match self.context.block_at(position) {
            Some(block) => classify(self.context.registry(), block),
            None => {
                if (position.x >> 4, position.z >> 4) != (self.context.position.x >> 4, self.context.position.z >> 4) {
                    self.unloaded.borrow_mut().insert(position);
                }
                Cell::Solid
            }
        }
    }
}

fn fluid_neighbor_change(context: &mut BlockContext) {
    if let Some(fluid) = fluid_at(context.registry(), context.block_id) {
        context.schedule(fluid.kind.tick_delay());
    }
}

fn fluid_scheduled_tick(context: &mut BlockContext) {
    let world = ContextWorld {
        context,
        unloaded: RefCell::new(HashSet::new()),
    };
    let changes = step(&world, context.position);
    let unloaded = world.unloaded.into_inner();
    for cell in unloaded {
        context.wait_for_chunk_of(cell);
    }
    for change in changes {
        let registry = context.registry();
        let block = match change.outcome {
            Outcome::Air => Some(context.air_id()),
            Outcome::Fluid(fluid) => fluid_block_id(registry, fluid),
            Outcome::Block(product) => registry.get_block_id(product.identifier()),
        };
        if let Some(block) = block {
            context.set_block(change.position, block);
        }
    }
}

pub fn fluid_behavior() -> BlockBehavior {
    BlockBehavior::default().on_neighbor_change(fluid_neighbor_change).on_scheduled_tick(fluid_scheduled_tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::BlockUpdatedMessage;
    use crate::level::level::Level;
    use crate::world::behavior::{BlockBehaviors, BlockTicks, BlockUpdates, MAX_SCHEDULED_TICKS_PER_TICK, process_block_behaviors};
    use crate::world::block::tests::flat_level;
    use std::collections::HashMap;

    const WATER: FluidKind = FluidKind::Water;
    const LAVA: FluidKind = FluidKind::Lava;
    const ORIGIN: IVec3 = IVec3::new(0, 1, 0);

    struct Grid {
        cells: HashMap<IVec3, Cell>,
        products: HashMap<IVec3, Product>,
    }

    impl Grid {
        fn flat() -> Self {
            Self {
                cells: HashMap::new(),
                products: HashMap::new(),
            }
        }

        fn put(&mut self, position: IVec3, fluid: Fluid) {
            self.cells.insert(position, Cell::Fluid(fluid));
        }

        fn wall(&mut self, position: IVec3) {
            self.cells.insert(position, Cell::Solid);
        }

        fn clear(&mut self, position: IVec3) {
            self.cells.insert(position, Cell::Open);
        }

        fn depth_at(&self, position: IVec3) -> Option<u8> {
            match self.cell(position) {
                Cell::Fluid(fluid) => Some(fluid.depth),
                _ => None,
            }
        }

        fn fluid_count(&self) -> usize {
            self.cells.values().filter(|cell| matches!(cell, Cell::Fluid(_))).count()
        }

        fn settle(&mut self, rounds: usize) {
            for _ in 0..rounds {
                let mut positions: Vec<IVec3> = self.cells.iter().filter(|(_, cell)| matches!(cell, Cell::Fluid(_))).map(|(position, _)| *position).collect();
                positions.sort_by_key(|position| (position.y, position.x, position.z));
                let mut changed = false;
                for position in positions {
                    for change in step(&*self, position) {
                        let cell = match change.outcome {
                            Outcome::Air => Cell::Open,
                            Outcome::Fluid(fluid) => Cell::Fluid(fluid),
                            Outcome::Block(product) => {
                                self.products.insert(change.position, product);
                                Cell::Solid
                            }
                        };
                        if self.cell(change.position) != cell {
                            changed = true;
                            self.cells.insert(change.position, cell);
                        }
                    }
                }
                if !changed {
                    return;
                }
            }
            panic!("did not settle");
        }
    }

    impl FluidWorld for Grid {
        fn cell(&self, position: IVec3) -> Cell {
            self.cells.get(&position).copied().unwrap_or(if position.y <= 0 { Cell::Solid } else { Cell::Open })
        }
    }

    #[test]
    fn a_step_reads_each_cell_once() {
        struct Counting<'a>(&'a Grid, std::cell::Cell<usize>);
        impl FluidWorld for Counting<'_> {
            fn cell(&self, position: IVec3) -> Cell {
                self.1.set(self.1.get() + 1);
                self.0.cell(position)
            }
        }
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::with_amount(WATER, 7));
        let counting = Counting(&grid, std::cell::Cell::new(0));
        step(&counting, ORIGIN);
        assert!(counting.1.get() <= 130, "{}", counting.1.get());
    }

    #[test]
    fn water_source_spreads_seven_blocks_on_flat_ground() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.settle(50);
        for distance in 1..=7 {
            assert_eq!(grid.depth_at(ORIGIN + IVec3::X * distance), Some(distance as u8));
            assert_eq!(grid.depth_at(ORIGIN + IVec3::NEG_Z * distance), Some(distance as u8));
        }
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X * 8), None);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::new(4, 0, 4)), None);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::new(3, 0, 3)), Some(6));
    }

    #[test]
    fn water_falls_down_a_hole_and_flows_toward_the_nearest_drop() {
        let mut grid = Grid::flat();
        grid.clear(IVec3::new(3, 0, 0));
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.settle(50);
        assert_eq!(grid.depth_at(IVec3::new(3, 0, 0)), Some(FALLING_DEPTH));
        assert_eq!(grid.depth_at(IVec3::new(3, 1, 0)), Some(3));
        assert_eq!(grid.depth_at(IVec3::new(-1, 1, 0)), None);
        assert_eq!(grid.depth_at(IVec3::new(0, 1, 1)), None);
        assert_eq!(grid.depth_at(IVec3::new(4, 1, 0)), None);
    }

    #[test]
    fn a_waterfall_lands_and_spreads_like_a_source() {
        let mut grid = Grid::flat();
        grid.put(IVec3::new(0, 5, 0), Fluid::source(WATER));
        for side in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            grid.wall(IVec3::new(0, 5, 0) + side);
        }
        grid.settle(80);
        for height in 1..5 {
            assert_eq!(grid.depth_at(IVec3::new(0, height, 0)), Some(FALLING_DEPTH));
        }
        assert_eq!(grid.depth_at(IVec3::new(1, 1, 0)), Some(1));
        assert_eq!(grid.depth_at(IVec3::new(7, 1, 0)), Some(7));
        assert_eq!(grid.depth_at(IVec3::new(1, 3, 0)), None);
    }

    #[test]
    fn two_water_sources_over_solid_ground_make_a_new_source() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.put(ORIGIN + IVec3::X * 2, Fluid::source(WATER));
        grid.settle(50);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X), Some(0));
    }

    #[test]
    fn a_source_below_counts_as_support_but_air_does_not() {
        let mut grid = Grid::flat();
        grid.put(IVec3::new(1, 0, 0), Fluid::source(WATER));
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.put(ORIGIN + IVec3::X * 2, Fluid::source(WATER));
        grid.settle(50);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X), Some(0));

        let mut over_air = Grid::flat();
        over_air.clear(IVec3::new(1, 0, 0));
        over_air.put(ORIGIN, Fluid::source(WATER));
        over_air.put(ORIGIN + IVec3::X * 2, Fluid::source(WATER));
        over_air.settle(50);
        assert_ne!(over_air.depth_at(ORIGIN + IVec3::X), Some(0));
    }

    #[test]
    fn lava_never_makes_new_sources() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(LAVA));
        grid.put(ORIGIN + IVec3::X * 2, Fluid::source(LAVA));
        grid.settle(50);
        assert!(grid.depth_at(ORIGIN + IVec3::X).is_some_and(|depth| depth > 0));
    }

    #[test]
    fn lava_reaches_three_blocks() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(LAVA));
        grid.settle(50);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X), Some(2));
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X * 2), Some(4));
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X * 3), Some(6));
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X * 4), None);
    }

    #[test]
    fn fluids_do_not_enter_solid_blocks() {
        let mut grid = Grid::flat();
        grid.wall(ORIGIN + IVec3::X);
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.settle(50);
        assert_eq!(grid.cell(ORIGIN + IVec3::X), Cell::Solid);
        assert_eq!(grid.depth_at(ORIGIN + IVec3::X * 2), Some(4));
    }

    #[test]
    fn water_reaching_a_lava_source_makes_obsidian() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.settle(50);
        grid.put(ORIGIN + IVec3::X * 3, Fluid::source(LAVA));
        grid.settle(50);
        assert_eq!(grid.products.get(&(ORIGIN + IVec3::X * 3)), Some(&Product::Obsidian));
    }

    #[test]
    fn lava_next_to_water_becomes_cobblestone_when_flowing() {
        let mut grid = Grid::flat();
        let lava_cell = ORIGIN + IVec3::X;
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.put(lava_cell, Fluid { kind: LAVA, depth: 2 });
        assert_eq!(
            step(&grid, lava_cell),
            vec![Change {
                position: lava_cell,
                outcome: Outcome::Block(Product::Cobblestone)
            }]
        );
    }

    #[test]
    fn water_falling_onto_lava_makes_obsidian_for_a_source_and_cobblestone_for_flowing() {
        for (lava, product) in [(Fluid::source(LAVA), Product::Obsidian), (Fluid { kind: LAVA, depth: 4 }, Product::Cobblestone)] {
            let mut grid = Grid::flat();
            grid.put(ORIGIN, lava);
            grid.put(ORIGIN + IVec3::Y, Fluid::source(WATER));
            let changes = step(&grid, ORIGIN + IVec3::Y);
            assert!(changes.contains(&Change {
                position: ORIGIN,
                outcome: Outcome::Block(product)
            }));
        }
    }

    #[test]
    fn lava_falling_onto_water_makes_stone() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.put(ORIGIN + IVec3::Y, Fluid::source(LAVA));
        let changes = step(&grid, ORIGIN + IVec3::Y);
        assert!(changes.contains(&Change {
            position: ORIGIN,
            outcome: Outcome::Block(Product::Stone)
        }));
    }

    #[test]
    fn flowing_water_dries_up_when_the_source_is_removed() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(WATER));
        grid.settle(50);
        assert!(grid.fluid_count() > 10);
        grid.clear(ORIGIN);
        grid.settle(100);
        assert_eq!(grid.fluid_count(), 0);
    }

    #[test]
    fn flowing_lava_dries_up_when_the_source_is_removed() {
        let mut grid = Grid::flat();
        grid.put(ORIGIN, Fluid::source(LAVA));
        grid.settle(50);
        grid.clear(ORIGIN);
        grid.settle(100);
        assert_eq!(grid.fluid_count(), 0);
    }

    struct Fixture {
        level: Level,
        registry: BlockRegistry,
        behaviors: BlockBehaviors,
        ticks: BlockTicks,
        updates: BlockUpdates,
    }

    impl Fixture {
        fn new() -> Self {
            let mut registry = BlockRegistry::new();
            registry.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
            let level = flat_level(&registry);
            let behaviors = BlockBehaviors::vanilla(&registry);
            Self {
                level,
                registry,
                behaviors,
                ticks: BlockTicks::default(),
                updates: BlockUpdates::default(),
            }
        }

        fn place(&mut self, position: IVec3, fluid: Fluid) {
            let id = fluid_block_id(&self.registry, fluid).unwrap();
            assert!(self.level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, id));
            self.updates.notify(0, position);
        }

        fn fluid(&self, position: IVec3) -> Option<Fluid> {
            fluid_at(&self.registry, self.level.get_block(0, position.x, position.y, position.z, 0)?)
        }

        fn step(&mut self, now: i64) -> Vec<BlockUpdatedMessage> {
            process_block_behaviors(&mut self.level, &self.registry, &self.behaviors, &mut self.ticks, &mut self.updates, now)
        }
    }

    #[test]
    fn behaviors_spread_a_placed_source_through_scheduled_ticks() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, Fluid::source(WATER));
        fixture.step(0);
        assert_eq!(fixture.fluid(origin + IVec3::X), None);
        for now in 1..=80 {
            fixture.step(now);
        }
        assert_eq!(fixture.fluid(origin + IVec3::X), Some(Fluid { kind: WATER, depth: 1 }));
        assert_eq!(fixture.fluid(origin + IVec3::X * 7), Some(Fluid { kind: WATER, depth: 7 }));
        assert_eq!(fixture.fluid(origin + IVec3::NEG_Z * 7), Some(Fluid { kind: WATER, depth: 7 }));
        assert!(fixture.ticks.is_empty());
    }

    #[test]
    fn behaviors_dry_a_pool_up_after_the_source_is_removed() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, Fluid::source(WATER));
        for now in 0..=80 {
            fixture.step(now);
        }
        let air = fixture.registry.get_block_id(block_id::AIR).unwrap();
        fixture.level.dimension_mut(0).unwrap().set_block(origin.x, origin.y, origin.z, 0, air);
        fixture.updates.notify(0, origin);
        for now in 81..=400 {
            fixture.step(now);
        }
        assert_eq!(fixture.fluid(origin + IVec3::X), None);
        assert_eq!(fixture.fluid(origin + IVec3::X * 7), None);
    }

    #[test]
    fn behaviors_turn_lava_next_to_water_into_obsidian() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, Fluid::source(LAVA));
        fixture.place(origin + IVec3::X, Fluid::source(WATER));
        for now in 0..=60 {
            fixture.step(now);
        }
        let obsidian = fixture.registry.get_block_id(block_id::OBSIDIAN).unwrap();
        assert_eq!(fixture.level.get_block(0, origin.x, origin.y, origin.z, 0), Some(obsidian));
    }

    #[test]
    fn fluid_ticks_respect_the_scheduled_tick_budget() {
        let mut fixture = Fixture::new();
        let id = fluid_block_id(&fixture.registry, Fluid::source(WATER)).unwrap();
        for index in 0..MAX_SCHEDULED_TICKS_PER_TICK + 10 {
            let position = IVec3::new((index % 16) as i32, 4 + (index / 16) as i32, 0);
            assert!(fixture.level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, id));
            fixture.ticks.schedule(0, position, id, 1);
        }
        fixture.step(1);
        let due = std::iter::from_fn(|| fixture.ticks.dimension_mut(0).pop_due(1)).count();
        assert_eq!(due, 10);
    }

    #[test]
    fn block_ids_round_trip_through_depth_and_kind() {
        let mut registry = BlockRegistry::new();
        registry.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        for kind in [WATER, LAVA] {
            for depth in 0..=15 {
                let fluid = Fluid { kind, depth };
                let id = fluid_block_id(&registry, fluid).unwrap();
                assert_eq!(fluid_at(&registry, id), Some(fluid));
            }
        }
    }

    #[test]
    fn plants_and_air_are_replaceable_and_stone_is_not() {
        let mut registry = BlockRegistry::new();
        registry.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let cell = |identifier: &str| classify(&registry, registry.get_block_id(identifier).unwrap());
        assert_eq!(cell(block_id::AIR), Cell::Open);
        assert_eq!(cell(block_id::POPPY), Cell::Open);
        assert_eq!(cell(block_id::SHORT_GRASS), Cell::Open);
        assert_eq!(cell(block_id::STONE), Cell::Solid);
        assert!(matches!(cell(block_id::WATER), Cell::Fluid(_)));
    }
}
