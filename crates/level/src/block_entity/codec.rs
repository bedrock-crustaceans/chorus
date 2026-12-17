use super::component::{BlockEntity, Idle, Pending, Unsaved};
use super::system::BlockEntitySystems;
use crate::generator::dimension::Dimension;
use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::{DetectChanges, Tick};
use bevy_ecs::component::{Component, ComponentId};
use bevy_ecs::prelude::{Changed, Commands, Entity, IntoScheduleConfigs, Query, Ref, RemovedComponents, Resource, With, World};
use bevy_ecs::system::{ReadOnlySystemParam, SystemParamItem, SystemState};
use bevy_ecs::world::EntityWorldMut;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::block_component::BlockComponent;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_core::schedule::Finish;
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::marker::PhantomData;
use std::sync::Arc;

pub struct Stored<'a> {
    pub pos: IVec3,
    pub nbt: Option<&'a nbtx::Compound>,
    pub(crate) dimension: &'a Dimension,
}

impl<'a> Stored<'a> {
    pub fn dimension(&self) -> &'a Dimension {
        self.dimension
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        self.dimension.resolve_block_tag(tag)
    }

    pub fn get(&self, key: &str) -> Option<&'a nbtx::Value> {
        self.nbt?.get(key.as_bytes())
    }
}

pub trait LoadFunction<D, C, Marker>: Send + Sync + 'static {
    type Param: ReadOnlySystemParam + 'static;

    fn load(&self, data: &D, stored: &Stored, param: SystemParamItem<Self::Param>) -> Option<C>;
}

pub trait SaveFunction<C, Marker>: Send + Sync + 'static {
    type Param: ReadOnlySystemParam + 'static;

    fn save(&self, component: &C, tag: &mut nbtx::Compound, param: SystemParamItem<Self::Param>);
}

#[doc(hidden)]
pub struct WithParams<P>(PhantomData<fn() -> P>);

impl<D: 'static, C: 'static, P: ReadOnlySystemParam + 'static, F> LoadFunction<D, C, WithParams<P>> for F
where
    F: Fn(&D, &Stored, P) -> Option<C> + Fn(&D, &Stored, SystemParamItem<P>) -> Option<C> + Send + Sync + 'static,
{
    type Param = P;

    fn load(&self, data: &D, stored: &Stored, param: SystemParamItem<P>) -> Option<C> {
        self(data, stored, param)
    }
}

impl<D: 'static, C: 'static, F> LoadFunction<D, C, ()> for F
where
    F: Fn(&D, &Stored) -> Option<C> + Send + Sync + 'static,
{
    type Param = ();

    fn load(&self, data: &D, stored: &Stored, _: ()) -> Option<C> {
        self(data, stored)
    }
}

impl<C: 'static, P: ReadOnlySystemParam + 'static, F> SaveFunction<C, WithParams<P>> for F
where
    F: Fn(&C, &mut nbtx::Compound, P) + Fn(&C, &mut nbtx::Compound, SystemParamItem<P>) + Send + Sync + 'static,
{
    type Param = P;

    fn save(&self, component: &C, tag: &mut nbtx::Compound, param: SystemParamItem<P>) {
        self(component, tag, param)
    }
}

impl<C: 'static, F> SaveFunction<C, ()> for F
where
    F: Fn(&C, &mut nbtx::Compound) + Send + Sync + 'static,
{
    type Param = ();

    fn save(&self, component: &C, tag: &mut nbtx::Compound, _: ()) {
        self(component, tag)
    }
}

pub(crate) type Insert = Box<dyn FnOnce(&mut EntityWorldMut) + Send>;

pub(crate) struct Loaded {
    pub insert: Insert,
    pub keys: Vec<Box<[u8]>>,
}

pub(crate) trait ErasedCodec: Send + Sync {
    fn component(&self) -> ComponentId;

    fn blocks(&self, registry: &BlockRegistry) -> Vec<BlockId>;

    fn load(&mut self, world: &World, registry: &BlockRegistry, block: BlockId, stored: &Stored) -> Option<Loaded>;

    fn save(&mut self, world: &World, entity: Entity, tag: &mut nbtx::Compound) -> bool;
}

struct TypedCodec<D, C, LM, SM, L: LoadFunction<D, C, LM>, S: SaveFunction<C, SM>> {
    load: L,
    save: S,
    load_state: SystemState<L::Param>,
    save_state: SystemState<S::Param>,
    component: ComponentId,
    marker: PhantomData<fn() -> (D, C, LM, SM)>,
}

fn fetch<'w, 's, P: ReadOnlySystemParam + 'static>(state: &'s mut SystemState<P>, world: &'w World) -> Option<SystemParamItem<'w, 's, P>> {
    match state.get(world) {
        Ok(param) => Some(param),
        Err(error) if error.skipped => None,
        Err(error) => panic!("block entity codec cannot run: {error}"),
    }
}

impl<D, C, LM, SM, L, S> ErasedCodec for TypedCodec<D, C, LM, SM, L, S>
where
    D: BlockComponent,
    C: Component,
    LM: 'static,
    SM: 'static,
    L: LoadFunction<D, C, LM>,
    S: SaveFunction<C, SM>,
{
    fn component(&self) -> ComponentId {
        self.component
    }

    fn blocks(&self, registry: &BlockRegistry) -> Vec<BlockId> {
        registry.blocks_with::<D>().collect()
    }

    fn load(&mut self, world: &World, registry: &BlockRegistry, block: BlockId, stored: &Stored) -> Option<Loaded> {
        let data = registry.component::<D>(block)?;
        let component = self.load.load(data, stored, fetch(&mut self.load_state, world)?)?;
        let mut keys = Vec::new();
        if stored.nbt.is_some() {
            let mut probe = nbtx::Compound::new();
            self.save.save(&component, &mut probe, fetch(&mut self.save_state, world)?);
            keys.extend(probe.keys().map(|key| Box::<[u8]>::from(key.as_slice())));
        }
        Some(Loaded {
            insert: Box::new(move |entity: &mut EntityWorldMut| {
                entity.insert(component);
            }),
            keys,
        })
    }

    fn save(&mut self, world: &World, entity: Entity, tag: &mut nbtx::Compound) -> bool {
        let Some(component) = world.get::<C>(entity) else { return false };
        let Some(param) = fetch(&mut self.save_state, world) else { return false };
        self.save.save(component, tag, param);
        true
    }
}

#[derive(Resource, Default)]
pub struct BlockEntityCodecs {
    pub(crate) codecs: Vec<Box<dyn ErasedCodec>>,
    synced: FxHashSet<ComponentId>,
    dispatch: FxHashMap<i32, Box<[usize]>>,
    blocks: Arc<FxHashSet<i32>>,
    built: Option<Tick>,
}

impl BlockEntityCodecs {
    fn register(&mut self, codec: Box<dyn ErasedCodec>) {
        self.codecs.push(codec);
        self.built = None;
    }

    pub(crate) fn refresh(&mut self, registry: &Ref<BlockRegistry>) -> bool {
        if self.built == Some(registry.last_changed()) {
            return false;
        }
        let mut dispatch: FxHashMap<i32, Vec<usize>> = registry.blocks_with::<BlockEntityComponent>().map(|block| (block.raw(), Vec::new())).collect();
        for (index, codec) in self.codecs.iter().enumerate() {
            for block in codec.blocks(registry) {
                if registry.has_component::<BlockEntityComponent>(block) {
                    dispatch.entry(block.raw()).or_default().push(index);
                }
            }
        }
        self.blocks = Arc::new(dispatch.keys().copied().collect());
        self.dispatch = dispatch.into_iter().map(|(block, indices)| (block, indices.into_boxed_slice())).collect();
        self.built = Some(registry.last_changed());
        true
    }

    pub(crate) fn blocks(&self) -> &Arc<FxHashSet<i32>> {
        &self.blocks
    }

    pub(crate) fn needs_entity(&self, block: i32) -> bool {
        self.dispatch.contains_key(&block)
    }

    pub(crate) fn codecs_of(&self, block: i32) -> &[usize] {
        self.dispatch.get(&block).map_or(&[], |indices| indices)
    }

    pub(crate) fn is_synced(&self, index: usize) -> bool {
        self.synced.contains(&self.codecs[index].component())
    }
}

fn track_removed<C: Component>(mut removed: RemovedComponents<C>, entities: Query<(), With<BlockEntity>>, mut commands: Commands) {
    for entity in removed.read() {
        if entities.contains(entity) {
            commands.entity(entity).try_insert((Pending, Unsaved));
        }
    }
}

fn track_changed<C: Component>(changed: Query<(Entity, Ref<BlockEntity>), Changed<C>>, mut commands: Commands) {
    for (entity, block_entity) in &changed {
        let mut entity = commands.entity(entity);
        entity.try_insert(Pending).try_remove::<Idle>();
        if !block_entity.is_added() {
            entity.try_insert(Unsaved);
        }
    }
}

type MakeCodec = Box<dyn Fn(&mut World) -> Box<dyn ErasedCodec> + Send + Sync>;

pub struct BlockEntityPlugin<D, C> {
    make: MakeCodec,
    marker: PhantomData<fn() -> (D, C)>,
}

impl<D: BlockComponent, C: Component> BlockEntityPlugin<D, C> {
    pub fn new<LM: 'static, SM: 'static, L: LoadFunction<D, C, LM> + Clone, S: SaveFunction<C, SM> + Clone>(load: L, save: S) -> Self {
        Self {
            make: Box::new(move |world| {
                Box::new(TypedCodec::<D, C, LM, SM, L, S> {
                    load: load.clone(),
                    save: save.clone(),
                    load_state: SystemState::new(world),
                    save_state: SystemState::new(world),
                    component: world.register_component::<C>(),
                    marker: PhantomData,
                })
            }),
            marker: PhantomData,
        }
    }
}

impl<D: BlockComponent, C: Component> Plugin for BlockEntityPlugin<D, C> {
    fn build(&self, app: &mut App) {
        let codec = (self.make)(app.world_mut());
        app.world_mut().get_resource_or_init::<BlockEntityCodecs>().register(codec);
        app.add_systems(Finish, (track_changed::<C>, track_removed::<C>).in_set(BlockEntitySystems::Track));
    }
}

pub struct BlockEntitySyncPlugin<C>(PhantomData<fn() -> C>);

impl<C: Component> Default for BlockEntitySyncPlugin<C> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<C: Component> Plugin for BlockEntitySyncPlugin<C> {
    fn build(&self, app: &mut App) {
        let component = app.world_mut().register_component::<C>();
        app.world_mut().get_resource_or_init::<BlockEntityCodecs>().synced.insert(component);
    }
}
