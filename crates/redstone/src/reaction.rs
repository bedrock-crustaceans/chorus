use super::devices::{Contacts, Environment};
use super::effects::{Effects, SoundData};
use super::power::Grid;
use super::signal::{Signal, SignalTable};
use crate::block::BlockId;
use crate::block::component::block_component::BlockComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::registry::block_registry::BlockRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Resource;
use glam::IVec3;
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

#[derive(Resource, Default)]
pub struct SignalDispatch {
    changed: Vec<Arc<Handler<Changed>>>,
    scheduled: Vec<Arc<Handler<Scheduled>>>,
    used: Vec<Arc<Handler<Used>>>,
    touched: Vec<Arc<Handler<Touched>>>,
    observed: Vec<Arc<Handler<Observed>>>,
    analog: Vec<Arc<AnalogHandler>>,
}

fn first<H>(handlers: &[Arc<H>], has_data: impl Fn(&H) -> fn(&BlockRegistry, BlockId) -> bool, registry: &BlockRegistry, block: BlockId) -> Option<(usize, Arc<H>)> {
    handlers
        .iter()
        .enumerate()
        .find(|(_, handler)| has_data(handler)(registry, block))
        .map(|(index, handler)| (index, handler.clone()))
}

impl SignalDispatch {
    pub fn resolve(&self, registry: &BlockRegistry, block: BlockId) -> Option<([Option<usize>; 6], BlockReaction)> {
        let changed = first(&self.changed, |handler| handler.has_data, registry, block);
        let scheduled = first(&self.scheduled, |handler| handler.has_data, registry, block);
        let used = first(&self.used, |handler| handler.has_data, registry, block);
        let touched = first(&self.touched, |handler| handler.has_data, registry, block);
        let observed = first(&self.observed, |handler| handler.has_data, registry, block);
        let analog = first(&self.analog, |handler| handler.has_data, registry, block);
        let key = [
            changed.as_ref().map(|(index, _)| *index),
            scheduled.as_ref().map(|(index, _)| *index),
            used.as_ref().map(|(index, _)| *index),
            touched.as_ref().map(|(index, _)| *index),
            observed.as_ref().map(|(index, _)| *index),
            analog.as_ref().map(|(index, _)| *index),
        ];
        if key.iter().all(Option::is_none) {
            return None;
        }
        let reaction = BlockReaction {
            changed: changed.map(|(_, handler)| handler),
            scheduled: scheduled.map(|(_, handler)| handler),
            used: used.map(|(_, handler)| handler),
            touched: touched.map(|(_, handler)| handler),
            observed: observed.map(|(_, handler)| handler),
            analog: analog.map(|(_, handler)| handler),
        };
        Some((key, reaction))
    }
}

pub struct BlockReaction {
    changed: Option<Arc<Handler<Changed>>>,
    scheduled: Option<Arc<Handler<Scheduled>>>,
    used: Option<Arc<Handler<Used>>>,
    touched: Option<Arc<Handler<Touched>>>,
    observed: Option<Arc<Handler<Observed>>>,
    analog: Option<Arc<AnalogHandler>>,
}

impl BlockReaction {
    pub fn changed(&self, cx: &mut SignalContext) {
        if let Some(handler) = &self.changed {
            (handler.run)(cx, ());
        }
    }

    pub fn scheduled(&self, cx: &mut SignalContext) {
        if let Some(handler) = &self.scheduled {
            (handler.run)(cx, ());
        }
    }

    pub fn used(&self, cx: &mut SignalContext) -> bool {
        self.used.as_ref().is_some_and(|handler| (handler.run)(cx, ()))
    }

    pub fn touched(&self, cx: &mut SignalContext, contacts: Contacts) {
        if let Some(handler) = &self.touched {
            (handler.run)(cx, contacts);
        }
    }

    pub fn observed(&self, cx: &mut SignalContext) {
        if let Some(handler) = &self.observed {
            (handler.run)(cx, ());
        }
    }

    pub fn analog(&self, grid: &Grid, position: IVec3) -> Option<u8> {
        let handler = self.analog.as_ref()?;
        (handler.level)(grid, position, grid.block(position)?)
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

    pub fn sound(&mut self, name: &'static str) {
        self.fx.sound(self.position, name, SoundData::Block);
    }
}
