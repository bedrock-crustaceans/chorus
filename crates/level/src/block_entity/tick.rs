use crate::block_tick::{BlockTicks, TickCtx};
use bevy_app::{App, Plugin};
use bevy_ecs::component::{Component, ComponentId};
use bevy_ecs::prelude::{Entity, World};
use bevy_ecs::system::{ReadOnlySystemParam, SystemParamItem, SystemState};
use std::marker::PhantomData;

pub trait BlockEntityTickFunction<C, Marker>: Send + Sync + 'static {
    type Param: ReadOnlySystemParam + 'static;

    fn run(&self, tick: &mut TickCtx, entity: Entity, component: &C, param: SystemParamItem<Self::Param>);
}

#[doc(hidden)]
pub struct WithTickParams<P>(PhantomData<fn() -> P>);

impl<C: 'static, P: ReadOnlySystemParam + 'static, F> BlockEntityTickFunction<C, WithTickParams<P>> for F
where
    F: Fn(&mut TickCtx, Entity, &C, P) + Fn(&mut TickCtx, Entity, &C, SystemParamItem<P>) + Send + Sync + 'static,
{
    type Param = P;

    fn run(&self, tick: &mut TickCtx, entity: Entity, component: &C, param: SystemParamItem<P>) {
        self(tick, entity, component, param)
    }
}

impl<C: 'static, F> BlockEntityTickFunction<C, ()> for F
where
    F: Fn(&mut TickCtx, Entity, &C) + Send + Sync + 'static,
{
    type Param = ();

    fn run(&self, tick: &mut TickCtx, entity: Entity, component: &C, _: ()) {
        self(tick, entity, component)
    }
}

pub(crate) trait ErasedEntityBehavior: Send + Sync {
    fn run(&mut self, tick: &mut TickCtx, entity: Entity);
}

struct TypedEntityBehavior<C, M, F: BlockEntityTickFunction<C, M>> {
    function: F,
    state: SystemState<F::Param>,
    marker: PhantomData<fn() -> (C, M)>,
}

impl<C: Component, M: 'static, F: BlockEntityTickFunction<C, M>> ErasedEntityBehavior for TypedEntityBehavior<C, M, F> {
    fn run(&mut self, tick: &mut TickCtx, entity: Entity) {
        let world = tick.world();
        let Some(component) = world.get::<C>(entity) else { return };
        match self.state.get(world) {
            Ok(param) => self.function.run(tick, entity, component, param),
            Err(error) if error.skipped => {}
            Err(error) => panic!("block entity tick for {} cannot run: {error}", std::any::type_name::<C>()),
        }
    }
}

pub(crate) struct EntityBehavior {
    pub behavior: Box<dyn ErasedEntityBehavior>,
    pub component: ComponentId,
    pub switches: Vec<ComponentId>,
}

type MakeEntityBehavior = Box<dyn Fn(&mut World) -> Box<dyn ErasedEntityBehavior> + Send + Sync>;

pub struct BlockEntityTickPlugin<C> {
    make: MakeEntityBehavior,
    switches: Vec<fn(&mut World) -> ComponentId>,
    marker: PhantomData<fn() -> C>,
}

impl<C: Component> BlockEntityTickPlugin<C> {
    pub fn new<M: 'static, F: BlockEntityTickFunction<C, M> + Clone>(function: F) -> Self {
        Self {
            make: Box::new(move |world| {
                Box::new(TypedEntityBehavior::<C, M, F> {
                    function: function.clone(),
                    state: SystemState::new(world),
                    marker: PhantomData,
                })
            }),
            switches: Vec::new(),
            marker: PhantomData,
        }
    }

    pub fn when<S: Component>(mut self) -> Self {
        self.switches.push(|world| world.register_component::<S>());
        self
    }
}

impl<C: Component> Plugin for BlockEntityTickPlugin<C> {
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let behavior = (self.make)(world);
        let component = world.register_component::<C>();
        let switches = self.switches.iter().map(|register| register(world)).collect();
        world.get_resource_or_init::<BlockTicks>().entities.push(EntityBehavior { behavior, component, switches });
    }

    fn is_unique(&self) -> bool {
        false
    }
}
