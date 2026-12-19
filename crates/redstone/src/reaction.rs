use super::devices::{Contacts, Environment};
use super::effects::{Effects, SoundData};
use super::power::Grid;
use super::signal::{Signal, SignalTable};
use crate::block::BlockId;
use crate::block::component::block_component::BlockComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::registry::block_registry::BlockRegistry;
use atomicow::CowArc;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Resource;
use glam::{IVec3, Vec3};
use std::sync::Arc;

pub trait SignalEvent: Sized + Send + Sync + 'static {
    type Input: Copy;
    type Output: Default;
    type Function<D: 'static>: Copy + Send + Sync + 'static;

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, input: Self::Input) -> Self::Output;

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>>;
}

pub struct Changed;
pub struct Scheduled;
pub struct Used;
pub struct Touched;
pub struct Observed;
pub struct Struck;
pub struct Viewed;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub point: Vec3,
    pub lingers: bool,
}

impl SignalEvent for Changed {
    type Input = ();
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, _: ()) {
        function(cx, data)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.changed
    }
}

impl SignalEvent for Scheduled {
    type Input = ();
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, _: ()) {
        function(cx, data)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.scheduled
    }
}

impl SignalEvent for Used {
    type Input = ();
    type Output = bool;
    type Function<D: 'static> = fn(&mut SignalContext, &D) -> bool;

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, _: ()) -> bool {
        function(cx, data)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.used
    }
}

impl SignalEvent for Touched {
    type Input = Contacts;
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D, Contacts);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, contacts: Contacts) {
        function(cx, data, contacts)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.touched
    }
}

impl SignalEvent for Observed {
    type Input = ();
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, _: ()) {
        function(cx, data)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.observed
    }
}

impl SignalEvent for Struck {
    type Input = Strike;
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D, Strike);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, strike: Strike) {
        function(cx, data, strike)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.struck
    }
}

impl SignalEvent for Viewed {
    type Input = usize;
    type Output = ();
    type Function<D: 'static> = fn(&mut SignalContext, &D, usize);

    fn call<D: 'static>(function: Self::Function<D>, cx: &mut SignalContext, data: &D, viewers: usize) {
        function(cx, data, viewers)
    }

    fn handlers(dispatch: &mut SignalDispatch) -> &mut Vec<Arc<Handler<Self>>> {
        &mut dispatch.viewed
    }
}

type Run<E> = Box<dyn Fn(&mut SignalContext, <E as SignalEvent>::Input) -> <E as SignalEvent>::Output + Send + Sync>;

pub struct Handler<E: SignalEvent> {
    has_data: fn(&BlockRegistry, BlockId) -> bool,
    run: Run<E>,
}

impl<E: SignalEvent> Handler<E> {
    fn new<D: BlockComponent>(function: E::Function<D>) -> Self {
        Self {
            has_data: BlockRegistry::has_component::<D>,
            run: Box::new(move |cx: &mut SignalContext, input: E::Input| match cx.data::<D>() {
                Some(data) => E::call(function, cx, data, input),
                None => E::Output::default(),
            }),
        }
    }
}

pub struct SignalPlugin<E: SignalEvent, D: BlockComponent> {
    function: E::Function<D>,
}

impl<E: SignalEvent, D: BlockComponent> SignalPlugin<E, D> {
    pub fn new(function: E::Function<D>) -> Self {
        Self { function }
    }
}

impl<E: SignalEvent, D: BlockComponent> Plugin for SignalPlugin<E, D> {
    fn build(&self, app: &mut App) {
        let mut dispatch = app.world_mut().get_resource_or_init::<SignalDispatch>();
        E::handlers(&mut dispatch).push(Arc::new(Handler::new::<D>(self.function)));
    }

    fn is_unique(&self) -> bool {
        false
    }
}

pub type SignalChangedPlugin<D> = SignalPlugin<Changed, D>;
pub type SignalScheduledPlugin<D> = SignalPlugin<Scheduled, D>;
pub type SignalUsedPlugin<D> = SignalPlugin<Used, D>;
pub type SignalTouchedPlugin<D> = SignalPlugin<Touched, D>;
pub type SignalObservedPlugin<D> = SignalPlugin<Observed, D>;
pub type SignalStruckPlugin<D> = SignalPlugin<Struck, D>;
pub type SignalViewedPlugin<D> = SignalPlugin<Viewed, D>;

type Level = Box<dyn Fn(&Grid, IVec3, BlockId) -> Option<u8> + Send + Sync>;

pub struct AnalogHandler {
    has_data: fn(&BlockRegistry, BlockId) -> bool,
    level: Level,
}

pub struct AnalogOutputPlugin<D: BlockComponent> {
    level: fn(&Grid, IVec3, &D) -> u8,
}

impl<D: BlockComponent> AnalogOutputPlugin<D> {
    pub fn new(level: fn(&Grid, IVec3, &D) -> u8) -> Self {
        Self { level }
    }
}

impl<D: BlockComponent> Plugin for AnalogOutputPlugin<D> {
    fn build(&self, app: &mut App) {
        let level = self.level;
        let handler = AnalogHandler {
            has_data: BlockRegistry::has_component::<D>,
            level: Box::new(move |grid: &Grid, position: IVec3, block: BlockId| Some(level(grid, position, grid.registries.blocks.component::<D>(block)?))),
        };
        app.world_mut().get_resource_or_init::<SignalDispatch>().analog.push(Arc::new(handler));
    }

    fn is_unique(&self) -> bool {
        false
    }
}

pub struct EmissionOutputPlugin<D: BlockComponent> {
    level: fn(&Grid, IVec3, &D) -> u8,
}

impl<D: BlockComponent> EmissionOutputPlugin<D> {
    pub fn new(level: fn(&Grid, IVec3, &D) -> u8) -> Self {
        Self { level }
    }
}

impl<D: BlockComponent> Plugin for EmissionOutputPlugin<D> {
    fn build(&self, app: &mut App) {
        let level = self.level;
        let handler = AnalogHandler {
            has_data: BlockRegistry::has_component::<D>,
            level: Box::new(move |grid: &Grid, position: IVec3, block: BlockId| Some(level(grid, position, grid.registries.blocks.component::<D>(block)?))),
        };
        app.world_mut().get_resource_or_init::<SignalDispatch>().emission.push(Arc::new(handler));
    }

    fn is_unique(&self) -> bool {
        false
    }
}

#[derive(Resource, Default)]
pub struct SignalDispatch {
    changed: Vec<Arc<Handler<Changed>>>,
    scheduled: Vec<Arc<Handler<Scheduled>>>,
    used: Vec<Arc<Handler<Used>>>,
    touched: Vec<Arc<Handler<Touched>>>,
    observed: Vec<Arc<Handler<Observed>>>,
    struck: Vec<Arc<Handler<Struck>>>,
    viewed: Vec<Arc<Handler<Viewed>>>,
    analog: Vec<Arc<AnalogHandler>>,
    emission: Vec<Arc<AnalogHandler>>,
}

type Matching<H> = Box<[Arc<H>]>;

fn matching<H>(handlers: &[Arc<H>], has_data: impl Fn(&H) -> fn(&BlockRegistry, BlockId) -> bool, registry: &BlockRegistry, block: BlockId) -> (Box<[usize]>, Matching<H>) {
    let (indices, matched): (Vec<usize>, Vec<Arc<H>>) = handlers
        .iter()
        .enumerate()
        .filter(|(_, handler)| has_data(handler)(registry, block))
        .map(|(index, handler)| (index, handler.clone()))
        .unzip();
    (indices.into_boxed_slice(), matched.into_boxed_slice())
}

pub type ReactionKey = [Box<[usize]>; 9];

impl SignalDispatch {
    pub fn resolve(&self, registry: &BlockRegistry, block: BlockId) -> Option<(ReactionKey, BlockReaction)> {
        let (changed_key, changed) = matching(&self.changed, |handler| handler.has_data, registry, block);
        let (scheduled_key, scheduled) = matching(&self.scheduled, |handler| handler.has_data, registry, block);
        let (used_key, used) = matching(&self.used, |handler| handler.has_data, registry, block);
        let (touched_key, touched) = matching(&self.touched, |handler| handler.has_data, registry, block);
        let (observed_key, observed) = matching(&self.observed, |handler| handler.has_data, registry, block);
        let (struck_key, struck) = matching(&self.struck, |handler| handler.has_data, registry, block);
        let (viewed_key, viewed) = matching(&self.viewed, |handler| handler.has_data, registry, block);
        let (analog_key, analog) = matching(&self.analog, |handler| handler.has_data, registry, block);
        let (emission_key, emission) = matching(&self.emission, |handler| handler.has_data, registry, block);
        let key = [changed_key, scheduled_key, used_key, touched_key, observed_key, struck_key, viewed_key, analog_key, emission_key];
        if key.iter().all(|indices| indices.is_empty()) {
            return None;
        }
        let reaction = BlockReaction {
            changed,
            scheduled,
            used,
            touched,
            observed,
            struck,
            viewed,
            analog,
            emission,
        };
        Some((key, reaction))
    }
}

pub struct BlockReaction {
    changed: Matching<Handler<Changed>>,
    scheduled: Matching<Handler<Scheduled>>,
    used: Matching<Handler<Used>>,
    touched: Matching<Handler<Touched>>,
    observed: Matching<Handler<Observed>>,
    struck: Matching<Handler<Struck>>,
    viewed: Matching<Handler<Viewed>>,
    analog: Matching<AnalogHandler>,
    emission: Matching<AnalogHandler>,
}

impl BlockReaction {
    pub fn changed(&self, cx: &mut SignalContext) {
        self.changed.iter().for_each(|handler| (handler.run)(cx, ()));
    }

    pub fn scheduled(&self, cx: &mut SignalContext) {
        self.scheduled.iter().for_each(|handler| (handler.run)(cx, ()));
    }

    pub fn used(&self, cx: &mut SignalContext) -> bool {
        let mut used = false;
        for handler in &self.used {
            used |= (handler.run)(cx, ());
        }
        used
    }

    pub fn touched(&self, cx: &mut SignalContext, contacts: Contacts) {
        self.touched.iter().for_each(|handler| (handler.run)(cx, contacts));
    }

    pub fn observed(&self, cx: &mut SignalContext) {
        self.observed.iter().for_each(|handler| (handler.run)(cx, ()));
    }

    pub fn struck(&self, cx: &mut SignalContext, strike: Strike) {
        self.struck.iter().for_each(|handler| (handler.run)(cx, strike));
    }

    pub fn viewed(&self, cx: &mut SignalContext, viewers: usize) {
        self.viewed.iter().for_each(|handler| (handler.run)(cx, viewers));
    }

    pub fn analog(&self, grid: &Grid, position: IVec3) -> Option<u8> {
        let block = grid.block(position)?;
        self.analog.iter().filter_map(|handler| (handler.level)(grid, position, block)).max()
    }

    pub fn emission(&self, grid: &Grid, position: IVec3) -> Option<u8> {
        let block = grid.block(position)?;
        self.emission.iter().filter_map(|handler| (handler.level)(grid, position, block)).max()
    }
}

pub struct SignalContext<'c, 'a> {
    pub grid: &'c Grid<'a>,
    pub position: IVec3,
    pub block: BlockId,
    pub signal: &'a Signal,
    pub now: i64,
    pub environment: Environment,
    pub contacts: Contacts,
    pub recent_toggles: usize,
    pub fx: &'c mut Effects,
}

impl<'a> SignalContext<'_, 'a> {
    pub fn data<D: BlockComponent>(&self) -> Option<&'a D> {
        self.grid.registries.blocks.component::<D>(self.block)
    }

    pub fn has<D: BlockComponent>(&self, position: IVec3) -> bool {
        self.grid.block(position).is_some_and(|block| self.grid.registries.blocks.has_component::<D>(block))
    }

    pub fn signals(&self) -> &'a SignalTable {
        self.grid.blocks.signals()
    }

    pub fn is_powered(&self) -> bool {
        self.grid.is_powered(self.position)
    }

    pub fn is_powered_at(&self, position: IVec3) -> bool {
        self.grid.is_powered(position)
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.grid.blocks.flag(self.block, name)
    }

    pub fn number(&self, name: &str) -> Option<i32> {
        self.grid.blocks.number(self.block, name)
    }

    pub fn facing(&self) -> BlockFace {
        self.signal.facing.unwrap_or(BlockFace::Down)
    }

    pub fn is_same_kind(&self, position: IVec3) -> bool {
        let other = self.grid.signal(position);
        other.reaction.is_some() && other.family == self.signal.family
    }

    pub fn set(&mut self, block: BlockId) {
        self.fx.set_block(self.position, block);
    }

    pub fn set_flag(&mut self, name: &str, value: bool) -> bool {
        let wanted = self.signals().with_flag(self.block, name, value);
        wanted.inspect(|block| self.fx.set_block(self.position, *block)).is_some()
    }

    pub fn switch(&mut self, active: bool) {
        if let Some(block) = self.signals().with_active(self.block, active) {
            self.fx.set_block(self.position, block);
        }
    }

    pub fn schedule(&mut self, delay: i64) {
        self.fx.schedule(self.position, delay);
    }

    pub fn sound(&mut self, name: impl Into<CowArc<'static, str>>) {
        self.fx.sound(self.position, name, SoundData::Block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::block_definition::BlockDefinition;

    #[derive(Clone, Copy, Debug)]
    struct First;

    impl BlockComponent for First {}

    #[derive(Clone, Copy, Debug)]
    struct Second;

    impl BlockComponent for Second {}

    static BOTH: BlockDefinition = crate::block::const_block! {
        identifier: "test:both",
        states: [],
        components: [First, Second],
        permutations: [],
    };

    fn changed_first(_: &mut SignalContext, _: &First) {}

    fn changed_second(_: &mut SignalContext, _: &Second) {}

    fn used_first(_: &mut SignalContext, _: &First) -> bool {
        false
    }

    #[test]
    fn a_block_with_several_signal_data_components_resolves_every_matching_handler() {
        let mut app = App::new();
        app.add_plugins((
            SignalChangedPlugin::<First>::new(changed_first),
            SignalChangedPlugin::<Second>::new(changed_second),
            SignalUsedPlugin::<First>::new(used_first),
        ));
        let dispatch = app.world_mut().remove_resource::<SignalDispatch>().expect("the plugins add the dispatch");
        let mut registry = BlockRegistry::new();
        registry.register(&BOTH);
        let block = registry.get_block_id("test:both").expect("registered");
        let (key, reaction) = dispatch.resolve(&registry, block).expect("the block reacts");
        assert_eq!(&*key[0], &[0, 1]);
        assert_eq!(&*key[2], &[0]);
        assert_eq!(reaction.changed.len(), 2);
        assert!(key[1].is_empty() && reaction.scheduled.is_empty());
    }
}
