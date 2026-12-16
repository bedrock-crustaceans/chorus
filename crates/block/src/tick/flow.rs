use super::{DimensionInfo, TickBehavior, TickComponent, TickContext, TickWorld};
use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::liquid_detection_component::{LiquidDetectionComponent, LiquidTouch, LiquidType};
use crate::component::solid_component::SolidComponent;
use crate::state::block_state::BlockState;
use atomicow::CowArc;
use glam::IVec3;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};

const LAYERS: usize = 2;
const SIDES: [IVec3; 4] = [IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];
const NEIGHBOURS: [IVec3; 6] = [IVec3::NEG_X, IVec3::X, IVec3::Z, IVec3::NEG_Z, IVec3::Y, IVec3::NEG_Y];
const HARDENING_SOURCES: [IVec3; 5] = [IVec3::Z, IVec3::NEG_Z, IVec3::X, IVec3::NEG_X, IVec3::Y];
const NO_DROP: i32 = 1000;
const STEEP_FLOW_FIRST: i32 = 5;
const STEEP_FLOW_LAST: i32 = 7;
const STEEP_FLOW_DROP: i32 = 3;
const FLAT_SLOPE_START: i32 = 1;
const DEFAULT_DEPTHS: DepthModel = DepthModel {
    state: "liquid_depth",
    max: 15,
    falling: 8,
    max_spread: 7,
};

#[derive(Debug)]
pub struct FlowTick {
    pub liquid: LiquidType,
    pub undetected: LiquidTouch,
    pub still: &'static str,
    pub flowing: &'static str,
    pub delay: u64,
    pub decay: i32,
    speed: Option<fn(&DimensionInfo) -> FlowSpeed>,
    pub slope_reach: i32,
    pub infinite_source: bool,
    pub hardening: Option<Hardening>,
    pub depths: DepthModel,
    levels: OnceLock<Vec<i32>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hardening {
    pub near: LiquidType,
    pub displaces_into: &'static str,
    pub source_into: &'static str,
    pub flow_into: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct DepthModel {
    pub state: &'static str,
    pub max: u8,
    pub falling: i32,
    pub max_spread: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowSpeed {
    pub delay: u64,
    pub decay: i32,
}

#[derive(Clone, Debug)]
pub struct Liquid {
    pub depth: u8,
    pub flow: CowArc<'static, FlowTick>,
}

impl FlowTick {
    pub const fn new(liquid: LiquidType, still: &'static str, flowing: &'static str) -> Self {
        Self::with_hardening(liquid, still, flowing, None)
    }

    pub const fn hardened(liquid: LiquidType, still: &'static str, flowing: &'static str, hardening: Hardening) -> Self {
        Self::with_hardening(liquid, still, flowing, Some(hardening))
    }

    const fn with_hardening(liquid: LiquidType, still: &'static str, flowing: &'static str, hardening: Option<Hardening>) -> Self {
        Self {
            liquid,
            undetected: LiquidTouch::Blocking,
            still,
            flowing,
            delay: 1,
            decay: 1,
            speed: None,
            slope_reach: 1,
            infinite_source: false,
            hardening,
            depths: DEFAULT_DEPTHS,
            levels: OnceLock::new(),
        }
    }

    pub const fn delay(mut self, delay: u64) -> Self {
        self.delay = delay;
        self
    }

    pub const fn decay(mut self, decay: i32) -> Self {
        self.decay = decay;
        self
    }

    pub const fn speed(mut self, speed: fn(&DimensionInfo) -> FlowSpeed) -> Self {
        self.speed = Some(speed);
        self
    }

    pub fn speed_in(&self, dimension: &DimensionInfo) -> FlowSpeed {
        match self.speed {
            Some(speed) => speed(dimension),
            None => FlowSpeed { delay: self.delay, decay: self.decay },
        }
    }

    pub const fn slope_reach(mut self, slope_reach: i32) -> Self {
        self.slope_reach = slope_reach;
        self
    }

    pub const fn infinite_source(mut self) -> Self {
        self.infinite_source = true;
        self
    }

    pub const fn depths(mut self, depths: DepthModel) -> Self {
        self.depths = depths;
        self
    }

    pub const fn undetected_touch(mut self, undetected: LiquidTouch) -> Self {
        self.undetected = undetected;
        self
    }

    pub fn liquid_block(&self, registry: &BlockRegistry, depth: u8) -> i32 {
        let levels = self.levels.get_or_init(|| {
            (0..=self.depths.max as i32)
                .map(|depth| {
                    if depth == 0 {
                        registry.get_block_id(self.still)
                    } else {
                        registry.get_block_id_with_states(self.flowing, &[(self.depths.state, BlockState::Int(depth))])
                    }
                    .map_or(0, BlockId::raw)
                })
                .collect()
        });
        levels[(depth as usize).min(self.depths.max as usize)]
    }
}

pub(super) fn blocks_by_detection(detection: Option<&LiquidDetectionComponent>, flow: &FlowTick) -> bool {
    detection.map_or(flow.undetected, |component| component.touches(&flow.liquid)) == LiquidTouch::Blocking
}

fn downcast_static(behavior: &'static dyn TickBehavior) -> Option<&'static FlowTick> {
    let any: &'static dyn Any = behavior;
    any.downcast_ref::<FlowTick>()
}

pub fn liquid_of(registry: &BlockRegistry, block: BlockId) -> Option<Liquid> {
    let flow = match &registry.component::<TickComponent>(block)?.behavior {
        CowArc::Static(behavior) => CowArc::Static(downcast_static(*behavior)?),
        CowArc::Borrowed(behavior) => CowArc::Static(downcast_static(*behavior)?),
        CowArc::Owned(behavior) => {
            let any: Arc<dyn Any + Send + Sync> = behavior.clone();
            CowArc::Owned(any.downcast::<FlowTick>().ok()?)
        }
    };
    let depth = match registry.get_permutation(block)?.get_state_value(flow.depths.state) {
        Some(BlockState::Int(depth)) => (*depth).clamp(0, flow.depths.max as i32) as u8,
        _ => 0,
    };
    Some(Liquid { depth, flow })
}

impl TickBehavior for FlowTick {
    fn kind(&self) -> super::TickKind {
        super::TickKind::Fluid
    }

    fn tick(&self, context: &mut TickContext) {
        let pos = context.pos;
        let block = context.block;
        let mut fluids = Fluids::new(&mut *context.world, context.dimension);
        if let Some(found) = fluids.liquid(block) {
            fluids.flow(pos, &found.flow);
        }
    }

    fn updates_neighbours(&self) -> bool {
        false
    }
}

#[derive(Clone)]
struct BlockInfo {
    liquid: Option<Liquid>,
    solid: bool,
    detection: Option<LiquidDetectionComponent>,
}

const CACHED_BLOCKS: usize = 12;

struct BlockCache {
    entries: RefCell<[(i32, Option<BlockInfo>); CACHED_BLOCKS]>,
    next: Cell<usize>,
}

impl BlockCache {
    fn new() -> Self {
        Self {
            entries: RefCell::new(std::array::from_fn(|_| (0, None))),
            next: Cell::new(0),
        }
    }

    fn get_or_insert(&self, block: i32, read: impl FnOnce() -> BlockInfo) -> BlockInfo {
        if let Some((_, Some(info))) = self.entries.borrow().iter().find(|(id, info)| *id == block && info.is_some()) {
            return info.clone();
        }
        let info = read();
        let slot = self.next.get();
        self.next.set((slot + 1) % CACHED_BLOCKS);
        self.entries.borrow_mut()[slot] = (block, Some(info.clone()));
        info
    }
}

pub struct Fluids<'a> {
    world: &'a mut dyn TickWorld,
    dimension: &'a DimensionInfo,
    cache: BlockCache,
}

impl<'a> Fluids<'a> {
    pub fn new(world: &'a mut dyn TickWorld, dimension: &'a DimensionInfo) -> Self {
        Self {
            world,
            dimension,
            cache: BlockCache::new(),
        }
    }

    fn info(&self, block: i32) -> BlockInfo {
        self.cache.get_or_insert(block, || {
            let registry = self.world.registry();
            BlockInfo {
                liquid: liquid_of(registry, BlockId(block)),
                solid: registry.component::<SolidComponent>(BlockId(block)).is_none_or(|component| component.solid),
                detection: registry.component::<LiquidDetectionComponent>(BlockId(block)).cloned(),
            }
        })
    }

    fn air(&self) -> i32 {
        self.world.registry().air().raw()
    }

    fn read(&self, pos: IVec3) -> i32 {
        self.world.get_block(pos, 0).unwrap_or_else(|| self.air())
    }

    fn read_layer(&self, pos: IVec3, layer: usize) -> i32 {
        self.world.get_block(pos, layer).unwrap_or_else(|| self.air())
    }

    pub fn liquid(&self, block: i32) -> Option<Liquid> {
        self.info(block).liquid
    }

    fn liquid_layer(&self, pos: IVec3) -> Option<(Liquid, usize)> {
        (0..LAYERS).find_map(|layer| self.liquid(self.read_layer(pos, layer)).map(|found| (found, layer)))
    }

    fn liquid_at(&self, pos: IVec3) -> Option<Liquid> {
        self.liquid_layer(pos).map(|(found, _)| found)
    }

    fn liquid_depth(&self, pos: IVec3, liquid: &LiquidType) -> Option<i32> {
        self.liquid_at(pos).filter(|found| found.flow.liquid == *liquid).map(|found| found.depth as i32)
    }

    fn holds(&self, block: i32, liquid: &LiquidType) -> bool {
        self.info(block).detection.is_some_and(|detection| detection.can_contain(liquid))
    }

    fn blocks_flow(&self, block: i32, flow: &FlowTick) -> bool {
        let info = self.info(block);
        info.liquid.is_none() && blocks_by_detection(info.detection.as_ref(), flow)
    }

    fn stops(&self, pos: IVec3, flow: &FlowTick) -> bool {
        self.blocks_flow(self.read(pos), flow)
    }

    fn is_solid(&self, block: i32) -> bool {
        self.info(block).solid
    }

    fn is_source(&self, block: i32) -> bool {
        self.info(block).liquid.as_ref().is_some_and(|found| found.depth == 0 && found.flow.infinite_source)
    }

    fn is_source_at(&self, pos: IVec3) -> bool {
        self.liquid_at(pos).is_some_and(|found| found.depth == 0 && found.flow.infinite_source)
    }

    fn liquid_block(&self, flow: &FlowTick, depth: u8) -> i32 {
        flow.liquid_block(self.world.registry(), depth)
    }

    pub fn resolve(&self, identifier: &str) -> i32 {
        self.world.registry().get_block_id(identifier).map_or_else(|| self.air(), BlockId::raw)
    }

    fn speed(&self, flow: &FlowTick) -> FlowSpeed {
        flow.speed_in(self.dimension)
    }

    fn occupies(held: &Option<Liquid>, liquid: &LiquidType) -> bool {
        held.as_ref().is_some_and(|held| held.flow.liquid == *liquid || held.flow.hardening.is_some())
    }

    fn replace_cell(&mut self, pos: IVec3, block: i32) {
        self.world.set_block(pos, 0, block);
        if self.liquid(self.read_layer(pos, 1)).is_some() {
            let air = self.air();
            self.world.set_block(pos, 1, air);
        }
    }

    fn place_liquid(&mut self, pos: IVec3, block: i32, liquid: &LiquidType) {
        let layer = usize::from(self.liquid(self.read(pos)).is_none() && self.holds(self.read(pos), liquid));
        self.world.set_block(pos, layer, block);
    }

    pub fn start_bubble_column(&mut self, base: IVec3, column: i32) {
        let mut above = base + IVec3::Y;
        while self.world.get_block(above, 0).is_some() {
            let here = self.read(above);
            if self.is_source(here) {
                self.world.set_block(above, 1, here);
                self.world.set_block(above, 0, column);
            } else if here != column || !self.is_source_at(above) {
                break;
            }
            above += IVec3::Y;
        }
    }

    fn wake_neighbours(&mut self, pos: IVec3) {
        for offset in NEIGHBOURS {
            let neighbour = pos + offset;
            let Some(found) = self.liquid_at(neighbour) else { continue };
            if found.flow.hardening.is_some() {
                self.harden(neighbour);
            }
            if self.liquid_depth(neighbour, &found.flow.liquid).is_some() {
                let delay = self.speed(&found.flow).delay;
                self.world.schedule(neighbour, delay);
            }
        }
    }

    fn harden(&mut self, pos: IVec3) {
        let Some(found) = self.liquid_at(pos) else { return };
        let Some(hardening) = found.flow.hardening.as_ref() else { return };
        if HARDENING_SOURCES.iter().any(|&offset| self.liquid_depth(pos + offset, &hardening.near).is_some()) {
            let identifier = if found.depth == 0 { hardening.source_into } else { hardening.flow_into };
            let hardness = self.resolve(identifier);
            self.replace_cell(pos, hardness);
        }
    }

    fn flow(&mut self, pos: IVec3, parameters: &FlowTick) {
        let liquid = &parameters.liquid;
        let Some((found, layer)) = self.liquid_layer(pos).filter(|(found, _)| found.flow.liquid == *liquid) else {
            return;
        };
        let mut depth = found.depth as i32;
        let drop = self.speed(parameters).decay;
        if depth >= 1 {
            depth = self.settle_depth(pos, layer, parameters, depth, drop);
        }
        let below = pos + IVec3::NEG_Y;
        if self.world.get_block(below, 0).is_some() {
            let held = self.liquid_at(below);
            if !Self::occupies(&held, liquid) && !self.stops(below, parameters) {
                if let Some(hardening) = parameters.hardening.as_ref().filter(|_| held.is_some()) {
                    let displaced = self.resolve(hardening.displaces_into);
                    self.replace_cell(below, displaced);
                } else {
                    self.spread_to(below, if depth >= parameters.depths.falling { depth } else { depth + parameters.depths.falling }, parameters);
                }
                return;
            }
        }
        if depth < 0 || depth != 0 && !self.stops(below, parameters) {
            return;
        }
        self.spread_sideways(pos, parameters, depth, drop);
    }

    fn settle_depth(&mut self, pos: IVec3, layer: usize, parameters: &FlowTick, depth: i32, drop: i32) -> i32 {
        let liquid = &parameters.liquid;
        let (mut nearest, mut sources) = (None::<i32>, 0);
        for side in SIDES {
            let Some(side_depth) = self.liquid_depth(pos + side, liquid) else { continue };
            sources += (side_depth == 0) as i32;
            nearest = Some(if side_depth >= parameters.depths.falling {
                0
            } else {
                nearest.map_or(side_depth, |lowest| lowest.min(side_depth))
            });
        }
        let mut target = nearest.map_or(-1, |lowest| if lowest + drop > parameters.depths.max_spread { -1 } else { lowest + drop });
        let above = self.liquid_depth(pos + IVec3::Y, liquid);
        if let Some(above) = above {
            target = if above >= parameters.depths.falling { above } else { above + parameters.depths.falling };
        }
        let below = pos + IVec3::NEG_Y;
        let below_solid = self.is_solid(self.read(below));
        let forms_source = sources >= 2 || sources == 1 && above == Some(0);
        if parameters.infinite_source && forms_source && (below_solid || self.liquid_depth(below, liquid) == Some(0)) {
            target = 0;
        }
        if target == depth {
            return depth;
        }
        if target < 0 {
            let air = self.air();
            self.world.set_block(pos, layer, air);
        } else {
            let block = self.liquid_block(parameters, target as u8);
            self.world.set_block(pos, layer, block);
            self.wake_neighbours(pos);
            let delay = self.speed(parameters).delay;
            self.world.schedule(pos, delay);
        }
        target
    }

    fn spread_sideways(&mut self, pos: IVec3, parameters: &FlowTick, depth: i32, drop: i32) {
        let liquid = &parameters.liquid;
        let mut costs = [NO_DROP; 4];
        for (index, side) in SIDES.into_iter().enumerate() {
            let next = pos + side;
            if self.stops(next, parameters) || self.liquid_depth(next, liquid) == Some(0) {
                continue;
            }
            costs[index] = if !self.stops(next + IVec3::NEG_Y, parameters) {
                0
            } else {
                let own = self.liquid_depth(pos, liquid).unwrap_or(-1);
                let start = if (STEEP_FLOW_FIRST..=STEEP_FLOW_LAST).contains(&own) {
                    own - STEEP_FLOW_DROP
                } else {
                    FLAT_SLOPE_START
                };
                self.drop_distance(next, start, index, parameters)
            };
        }
        let next_depth = if depth >= parameters.depths.falling { 1 } else { depth + drop };
        if next_depth > parameters.depths.max_spread {
            return;
        }
        let cheapest = costs.into_iter().min().unwrap_or(NO_DROP);
        for (index, side) in SIDES.into_iter().enumerate() {
            if costs[index] == cheapest {
                self.spread_to(pos + side, next_depth, parameters);
            }
        }
    }

    fn drop_distance(&self, from: IVec3, pass: i32, entered_by: usize, parameters: &FlowTick) -> i32 {
        let liquid = &parameters.liquid;
        let mut best = NO_DROP;
        for (index, side) in SIDES.into_iter().enumerate() {
            if index == entered_by ^ 1 {
                continue;
            }
            let next = from + side;
            if self.stops(next, parameters) || self.liquid_depth(next, liquid) == Some(0) {
                continue;
            }
            if !self.stops(next + IVec3::NEG_Y, parameters) {
                return pass;
            }
            if pass < parameters.slope_reach {
                best = best.min(self.drop_distance(next, pass + 1, index, parameters));
            }
        }
        best
    }

    fn spread_to(&mut self, pos: IVec3, depth: i32, parameters: &FlowTick) {
        if self.world.get_block(pos, 0).is_none() {
            return;
        }
        if Self::occupies(&self.liquid_at(pos), &parameters.liquid) || self.stops(pos, parameters) {
            return;
        }
        let block = self.liquid_block(parameters, depth as u8);
        self.place_liquid(pos, block, &parameters.liquid);
        self.wake_neighbours(pos);
        let delay = self.speed(parameters).delay;
        self.world.schedule(pos, delay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::liquid_detection_component::LiquidRule;

    #[test]
    fn a_custom_liquid_passes_or_stops_by_the_rule_or_the_unlisted_touch() {
        use crate::component::liquid_detection_component::LiquidType;
        const HONEY: LiquidType = LiquidType::new("honey");
        let honey = FlowTick::new(HONEY, "honey", "flowing_honey").delay(20).decay(1).slope_reach(2).depths(DEFAULT_DEPTHS);
        const LETS_HONEY_THROUGH: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(HONEY)]),
            unlisted: LiquidTouch::Blocking,
        };
        const BLOCKS_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(LiquidType::WATER)]),
            unlisted: LiquidTouch::Blocking,
        };
        const PASSES_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::containing(LiquidType::WATER)]),
            unlisted: LiquidTouch::Broken,
        };
        assert!(!blocks_by_detection(Some(&LETS_HONEY_THROUGH), &honey));
        assert!(blocks_by_detection(Some(&BLOCKS_HONEY_BY_DEFAULT), &honey));
        assert!(!blocks_by_detection(Some(&PASSES_HONEY_BY_DEFAULT), &honey));
        assert!(blocks_by_detection(None, &honey));
        assert!(!blocks_by_detection(None, &FlowTick::new(HONEY, "honey", "flowing_honey").undetected_touch(LiquidTouch::Broken)));
    }
}
