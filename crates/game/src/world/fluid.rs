use crate::block::BlockId;
use crate::block::component::liquid_component::{FlowSpeed, Liquid, LiquidComponent, liquid_of};
use crate::block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidType};
use crate::block::component::solid_component::SolidComponent;
use crate::block::tick::FeedsBubbleColumn;
use crate::level::block_tick::TickCtx;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::change_detection::{DetectChanges, Tick};
use bevy_ecs::prelude::{Local, Res};
use glam::IVec3;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

const LAYERS: usize = 2;
const SIDES: [IVec3; 4] = [IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];
const NEIGHBOURS: [IVec3; 6] = [IVec3::NEG_X, IVec3::X, IVec3::Z, IVec3::NEG_Z, IVec3::Y, IVec3::NEG_Y];
const HARDENING_SOURCES: [IVec3; 5] = [IVec3::Z, IVec3::NEG_Z, IVec3::X, IVec3::NEG_X, IVec3::Y];
const NO_DROP: i32 = 1000;
const STEEP_FLOW_FIRST: i32 = 5;
const STEEP_FLOW_LAST: i32 = 7;
const STEEP_FLOW_DROP: i32 = 3;
const FLAT_SLOPE_START: i32 = 1;
const CACHED_BLOCKS: usize = 12;

#[derive(Default)]
pub struct FluidLevels {
    built: Option<Tick>,
    levels: FxHashMap<BlockId, Arc<[BlockId]>>,
}

impl FluidLevels {
    fn refresh(&mut self, registry: &Res<BlockRegistry>) {
        if self.built == Some(registry.last_changed()) {
            return;
        }
        let mut by_liquid: FxHashMap<&'static str, Option<Arc<[BlockId]>>> = FxHashMap::default();
        self.levels.clear();
        for block in registry.blocks_with::<LiquidComponent>() {
            let Some(fluid) = registry.component::<LiquidComponent>(block) else { continue };
            let levels = by_liquid
                .entry(fluid.still)
                .or_insert_with(|| (0..=fluid.depths.max).map(|depth| fluid.liquid_block(registry, depth)).collect::<Option<Arc<[BlockId]>>>());
            if let Some(levels) = levels {
                self.levels.insert(block, levels.clone());
            }
        }
        self.built = Some(registry.last_changed());
    }
}

pub fn flow(tick: &mut TickCtx, fluid: &LiquidComponent, (registry, mut levels): (Res<BlockRegistry>, Local<FluidLevels>)) {
    levels.refresh(&registry);
    let Some(blocks) = levels.levels.get(&tick.id()) else { return };
    let pos = tick.pos();
    Fluids::new(tick).flow(pos, Flowing { fluid, levels: blocks });
}

pub fn feed_bubble_column(tick: &mut TickCtx, feeds: &FeedsBubbleColumn) {
    let pos = tick.pos();
    let mut fluids = Fluids::new(tick);
    let column = fluids.resolve(feeds.column);
    fluids.start_bubble_column(pos, column);
}

#[derive(Clone, Copy)]
struct Flowing<'f> {
    fluid: &'f LiquidComponent,
    levels: &'f [BlockId],
}

impl Flowing<'_> {
    fn block(&self, depth: i32) -> BlockId {
        self.levels[(depth as u8).min(self.fluid.depths.max) as usize]
    }
}

#[derive(Clone, Copy)]
struct BlockInfo<'a> {
    liquid: Option<Liquid<'a>>,
    solid: bool,
    detection: Option<&'a LiquidDetectionComponent>,
}

struct BlockCache<'a> {
    entries: RefCell<[(BlockId, Option<BlockInfo<'a>>); CACHED_BLOCKS]>,
    next: Cell<usize>,
}

impl<'a> BlockCache<'a> {
    fn new() -> Self {
        Self {
            entries: RefCell::new([(BlockId(0), None); CACHED_BLOCKS]),
            next: Cell::new(0),
        }
    }

    fn get_or_insert(&self, block: BlockId, read: impl FnOnce() -> BlockInfo<'a>) -> BlockInfo<'a> {
        if let Some((_, Some(info))) = self.entries.borrow().iter().find(|(id, info)| *id == block && info.is_some()) {
            return *info;
        }
        let info = read();
        let slot = self.next.get();
        self.next.set((slot + 1) % CACHED_BLOCKS);
        self.entries.borrow_mut()[slot] = (block, Some(info));
        info
    }
}

struct Fluids<'t, 'a> {
    tick: &'t mut TickCtx<'a>,
    registry: &'a BlockRegistry,
    cache: BlockCache<'a>,
}

impl<'t, 'a> Fluids<'t, 'a> {
    fn new(tick: &'t mut TickCtx<'a>) -> Self {
        let registry = tick.registry();
        Self {
            tick,
            registry,
            cache: BlockCache::new(),
        }
    }

    fn info(&self, block: BlockId) -> BlockInfo<'a> {
        let registry = self.registry;
        self.cache.get_or_insert(block, || BlockInfo {
            liquid: liquid_of(registry, block),
            solid: registry.component::<SolidComponent>(block).is_none_or(|component| component.solid),
            detection: registry.component::<LiquidDetectionComponent>(block),
        })
    }

    fn air(&self) -> BlockId {
        self.registry.air()
    }

    fn read(&self, pos: IVec3) -> BlockId {
        self.read_layer(pos, 0)
    }

    fn read_layer(&self, pos: IVec3, layer: usize) -> BlockId {
        self.tick.at(pos, layer).unwrap_or_else(|| self.air())
    }

    fn liquid(&self, block: BlockId) -> Option<Liquid<'a>> {
        self.info(block).liquid
    }

    fn liquid_layer(&self, pos: IVec3) -> Option<(Liquid<'a>, usize)> {
        (0..LAYERS).find_map(|layer| self.liquid(self.read_layer(pos, layer)).map(|found| (found, layer)))
    }

    fn liquid_at(&self, pos: IVec3) -> Option<Liquid<'a>> {
        self.liquid_layer(pos).map(|(found, _)| found)
    }

    fn liquid_depth(&self, pos: IVec3, liquid: &LiquidType) -> Option<i32> {
        self.liquid_at(pos).filter(|found| found.component.liquid_type == *liquid).map(|found| found.depth as i32)
    }

    fn holds(&self, block: BlockId, liquid: &LiquidType) -> bool {
        self.info(block).detection.is_some_and(|detection| detection.can_contain(liquid))
    }

    fn blocks_flow(&self, block: BlockId, fluid: &LiquidComponent) -> bool {
        let info = self.info(block);
        info.liquid.is_none() && fluid.is_blocked_by(info.detection)
    }

    fn stops(&self, pos: IVec3, fluid: &LiquidComponent) -> bool {
        self.blocks_flow(self.read(pos), fluid)
    }

    fn is_solid(&self, block: BlockId) -> bool {
        self.info(block).solid
    }

    fn is_source(&self, block: BlockId) -> bool {
        self.info(block).liquid.is_some_and(|found| found.depth == 0 && found.component.infinite_source)
    }

    fn is_source_at(&self, pos: IVec3) -> bool {
        self.liquid_at(pos).is_some_and(|found| found.depth == 0 && found.component.infinite_source)
    }

    fn resolve(&self, identifier: &str) -> BlockId {
        self.registry.get_block_id(identifier).unwrap_or_else(|| self.air())
    }

    fn speed(&self, fluid: &LiquidComponent) -> FlowSpeed {
        fluid.speed_in(self.tick.dimension())
    }

    fn occupies(held: Option<Liquid>, liquid: &LiquidType) -> bool {
        held.is_some_and(|held| held.component.liquid_type == *liquid || held.component.hardening.is_some())
    }

    fn replace_cell(&mut self, pos: IVec3, block: BlockId) {
        self.tick.set_quiet(pos, 0, block);
        if self.liquid(self.read_layer(pos, 1)).is_some() {
            let air = self.air();
            self.tick.set_quiet(pos, 1, air);
        }
    }

    fn place_liquid(&mut self, pos: IVec3, block: BlockId, liquid: &LiquidType) {
        let layer = usize::from(self.liquid(self.read(pos)).is_none() && self.holds(self.read(pos), liquid));
        self.tick.set_quiet(pos, layer, block);
    }

    fn start_bubble_column(&mut self, base: IVec3, column: BlockId) {
        let mut above = base + IVec3::Y;
        while self.tick.at(above, 0).is_some() {
            let here = self.read(above);
            if self.is_source(here) {
                self.tick.set_quiet(above, 1, here);
                self.tick.set_quiet(above, 0, column);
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
            if found.component.hardening.is_some() {
                self.harden(neighbour);
            }
            if let Some((found, layer)) = self.liquid_layer(neighbour) {
                let (block, delay) = (self.read_layer(neighbour, layer), self.speed(found.component).delay);
                self.tick.schedule(neighbour, block, delay, 0);
            }
        }
    }

    fn harden(&mut self, pos: IVec3) {
        let Some(found) = self.liquid_at(pos) else { return };
        let Some(hardening) = found.component.hardening.as_ref() else { return };
        if HARDENING_SOURCES.iter().any(|&offset| self.liquid_depth(pos + offset, &hardening.near).is_some()) {
            let identifier = if found.depth == 0 { hardening.source_into } else { hardening.flow_into };
            let hardness = self.resolve(identifier);
            self.replace_cell(pos, hardness);
        }
    }

    fn flow(&mut self, pos: IVec3, flowing: Flowing) {
        let fluid = flowing.fluid;
        let liquid = &fluid.liquid_type;
        let Some((found, layer)) = self.liquid_layer(pos).filter(|(found, _)| found.component.liquid_type == *liquid) else {
            return;
        };
        let mut depth = found.depth as i32;
        let drop = self.speed(fluid).decay;
        if depth >= 1 {
            depth = self.settle_depth(pos, layer, flowing, depth, drop);
        }
        let below = pos + IVec3::NEG_Y;
        if self.tick.at(below, 0).is_some() {
            let held = self.liquid_at(below);
            if !Self::occupies(held, liquid) && !self.stops(below, fluid) {
                if let Some(hardening) = fluid.hardening.as_ref().filter(|_| held.is_some()) {
                    let displaced = self.resolve(hardening.displaces_into);
                    self.replace_cell(below, displaced);
                } else {
                    self.spread_to(below, if depth >= fluid.depths.falling { depth } else { depth + fluid.depths.falling }, flowing);
                }
                return;
            }
        }
        if depth < 0 || depth != 0 && !self.stops(below, fluid) {
            return;
        }
        self.spread_sideways(pos, flowing, depth, drop);
    }

    fn settle_depth(&mut self, pos: IVec3, layer: usize, flowing: Flowing, depth: i32, drop: i32) -> i32 {
        let fluid = flowing.fluid;
        let liquid = &fluid.liquid_type;
        let (mut nearest, mut sources) = (None::<i32>, 0);
        for side in SIDES {
            let Some(side_depth) = self.liquid_depth(pos + side, liquid) else { continue };
            sources += (side_depth == 0) as i32;
            nearest = Some(if side_depth >= fluid.depths.falling {
                0
            } else {
                nearest.map_or(side_depth, |lowest| lowest.min(side_depth))
            });
        }
        let mut target = nearest.map_or(-1, |lowest| if lowest + drop > fluid.depths.max_spread { -1 } else { lowest + drop });
        let above = self.liquid_depth(pos + IVec3::Y, liquid);
        if let Some(above) = above {
            target = if above >= fluid.depths.falling { above } else { above + fluid.depths.falling };
        }
        let below = pos + IVec3::NEG_Y;
        let below_solid = self.is_solid(self.read(below));
        let forms_source = sources >= 2 || sources == 1 && above == Some(0);
        if fluid.infinite_source && forms_source && (below_solid || self.liquid_depth(below, liquid) == Some(0)) {
            target = 0;
        }
        if target == depth {
            return depth;
        }
        if target < 0 {
            let air = self.air();
            self.tick.set_quiet(pos, layer, air);
        } else {
            let block = flowing.block(target);
            self.tick.set_quiet(pos, layer, block);
            self.wake_neighbours(pos);
            let delay = self.speed(fluid).delay;
            self.tick.schedule(pos, block, delay, 0);
        }
        target
    }

    fn spread_sideways(&mut self, pos: IVec3, flowing: Flowing, depth: i32, drop: i32) {
        let fluid = flowing.fluid;
        let liquid = &fluid.liquid_type;
        let mut costs = [NO_DROP; 4];
        for (index, side) in SIDES.into_iter().enumerate() {
            let next = pos + side;
            if self.stops(next, fluid) || self.liquid_depth(next, liquid) == Some(0) {
                continue;
            }
            costs[index] = if !self.stops(next + IVec3::NEG_Y, fluid) {
                0
            } else {
                let own = self.liquid_depth(pos, liquid).unwrap_or(-1);
                let start = if (STEEP_FLOW_FIRST..=STEEP_FLOW_LAST).contains(&own) {
                    own - STEEP_FLOW_DROP
                } else {
                    FLAT_SLOPE_START
                };
                self.drop_distance(next, start, index, fluid)
            };
        }
        let next_depth = if depth >= fluid.depths.falling { 1 } else { depth + drop };
        if next_depth > fluid.depths.max_spread {
            return;
        }
        let cheapest = costs.into_iter().min().unwrap_or(NO_DROP);
        for (index, side) in SIDES.into_iter().enumerate() {
            if costs[index] == cheapest {
                self.spread_to(pos + side, next_depth, flowing);
            }
        }
    }

    fn drop_distance(&self, from: IVec3, pass: i32, entered_by: usize, fluid: &LiquidComponent) -> i32 {
        let liquid = &fluid.liquid_type;
        let mut best = NO_DROP;
        for (index, side) in SIDES.into_iter().enumerate() {
            if index == entered_by ^ 1 {
                continue;
            }
            let next = from + side;
            if self.stops(next, fluid) || self.liquid_depth(next, liquid) == Some(0) {
                continue;
            }
            if !self.stops(next + IVec3::NEG_Y, fluid) {
                return pass;
            }
            if pass < fluid.slope_reach {
                best = best.min(self.drop_distance(next, pass + 1, index, fluid));
            }
        }
        best
    }

    fn spread_to(&mut self, pos: IVec3, depth: i32, flowing: Flowing) {
        if self.tick.at(pos, 0).is_none() {
            return;
        }
        let liquid = &flowing.fluid.liquid_type;
        if Self::occupies(self.liquid_at(pos), liquid) || self.stops(pos, flowing.fluid) {
            return;
        }
        let block = flowing.block(depth);
        self.place_liquid(pos, block, liquid);
        self.wake_neighbours(pos);
        let delay = self.speed(flowing.fluid).delay;
        self.tick.schedule(pos, block, delay, 0);
    }
}
