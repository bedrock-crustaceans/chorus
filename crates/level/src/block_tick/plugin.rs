use super::context::TickCtx;
use super::runner::BlockTicks;
use bevy_app::{App, Plugin};
use bevy_ecs::component::{Component, ComponentId};
use bevy_ecs::system::{ReadOnlySystemParam, SystemParamItem, SystemState};
use bevy_ecs::world::World;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::block_component::BlockComponent;
use std::marker::PhantomData;

pub trait TickFunction<D, Marker>: Send + Sync + 'static {
    type Param: ReadOnlySystemParam + 'static;

    fn run(&self, tick: &mut TickCtx, data: &D, param: SystemParamItem<Self::Param>);
}

#[doc(hidden)]
pub struct WithParam<P>(PhantomData<fn() -> P>);

impl<D: 'static, P: ReadOnlySystemParam + 'static, F> TickFunction<D, WithParam<P>> for F
where
    F: Fn(&mut TickCtx, &D, P) + Fn(&mut TickCtx, &D, SystemParamItem<P>) + Send + Sync + 'static,
{
    type Param = P;

    fn run(&self, tick: &mut TickCtx, data: &D, param: SystemParamItem<P>) {
        self(tick, data, param)
    }
}

impl<D: 'static, F> TickFunction<D, ()> for F
where
    F: Fn(&mut TickCtx, &D) + Send + Sync + 'static,
{
    type Param = ();

    fn run(&self, tick: &mut TickCtx, data: &D, _: ()) {
        self(tick, data)
    }
}

pub(crate) trait ErasedBehavior: Send + Sync {
    fn blocks(&self, registry: &BlockRegistry) -> Vec<BlockId>;

    fn has_data(&self, registry: &BlockRegistry, block: BlockId) -> bool;

    fn run(&mut self, tick: &mut TickCtx);
}

struct TypedBehavior<D, M, F: TickFunction<D, M>> {
    function: F,
    state: SystemState<F::Param>,
    marker: PhantomData<fn() -> (D, M)>,
}

impl<D: BlockComponent, M: 'static, F: TickFunction<D, M>> ErasedBehavior for TypedBehavior<D, M, F> {
    fn blocks(&self, registry: &BlockRegistry) -> Vec<BlockId> {
        registry.blocks_with::<D>().collect()
    }

    fn has_data(&self, registry: &BlockRegistry, block: BlockId) -> bool {
        registry.has_component::<D>(block)
    }

    fn run(&mut self, tick: &mut TickCtx) {
        let Some(data) = tick.registry().component::<D>(tick.id()) else { return };
        match self.state.get(tick.world()) {
            Ok(param) => self.function.run(tick, data, param),
            Err(error) if error.skipped => {}
            Err(error) => panic!("block tick behaviour for {} cannot run: {error}", std::any::type_name::<D>()),
        }
    }
}

type MakeBehavior = Box<dyn Fn(&mut World) -> Box<dyn ErasedBehavior> + Send + Sync>;

struct BehaviorSpec {
    make: MakeBehavior,
    switches: Vec<fn(&mut World) -> ComponentId>,
}

impl BehaviorSpec {
    fn new<D: BlockComponent, M: 'static, F: TickFunction<D, M> + Clone>(function: F) -> Self {
        Self {
            make: Box::new(move |world| {
                Box::new(TypedBehavior::<D, M, F> {
                    function: function.clone(),
                    state: SystemState::new(world),
                    marker: PhantomData,
                })
            }),
            switches: Vec::new(),
        }
    }

    fn when<S: Component>(&mut self) {
        self.switches.push(|world| world.register_component::<S>());
    }

    fn build(&self, world: &mut World) -> (Box<dyn ErasedBehavior>, Vec<ComponentId>) {
        let behavior = (self.make)(world);
        let switches = self.switches.iter().map(|register| register(world)).collect();
        (behavior, switches)
    }
}

pub struct ScheduledTickPlugin<D> {
    spec: BehaviorSpec,
    keep_generated: bool,
    data: PhantomData<fn() -> D>,
}

impl<D: BlockComponent> ScheduledTickPlugin<D> {
    pub fn new<M: 'static, F: TickFunction<D, M> + Clone>(function: F) -> Self {
        Self {
            spec: BehaviorSpec::new(function),
            keep_generated: false,
            data: PhantomData,
        }
    }

    pub fn when<S: Component>(mut self) -> Self {
        self.spec.when::<S>();
        self
    }

    pub fn keep_generated(mut self) -> Self {
        self.keep_generated = true;
        self
    }
}

impl<D: BlockComponent> Plugin for ScheduledTickPlugin<D> {
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let (behavior, switches) = self.spec.build(world);
        world.get_resource_or_init::<BlockTicks>().scheduled.register(behavior, switches, self.keep_generated);
    }

    fn is_unique(&self) -> bool {
        false
    }
}

pub struct RandomTickPlugin<D> {
    spec: BehaviorSpec,
    data: PhantomData<fn() -> D>,
}

impl<D: BlockComponent> RandomTickPlugin<D> {
    pub fn new<M: 'static, F: TickFunction<D, M> + Clone>(function: F) -> Self {
        Self {
            spec: BehaviorSpec::new(function),
            data: PhantomData,
        }
    }

    pub fn when<S: Component>(mut self) -> Self {
        self.spec.when::<S>();
        self
    }
}

impl<D: BlockComponent> Plugin for RandomTickPlugin<D> {
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let (behavior, switches) = self.spec.build(world);
        world.get_resource_or_init::<BlockTicks>().random.register(behavior, switches, false);
    }

    fn is_unique(&self) -> bool {
        false
    }
}
