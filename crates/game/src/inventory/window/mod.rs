pub mod sync;

use crate::block::BlockId;
use crate::block::component::window_component::{OpeningFeedback, WindowComponent, WindowKind};
use crate::entity::components::transform::Transform;
use crate::inventory::{CraftOffer, EnderChest, Inventory, InventoryActivity, InventoryChanged, InventoryStage, PlayerInventory, WindowScratch};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::{BlockStage, Blocks, Finish, FinishStage, PlayerStage, Players};
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityBehaviors, BlockEntityEnv, BlockEntityKey, BlockEntityState, BlockEntitySystems, BlockEntityUpdated, group_by_key};
use crate::world::workbench::{OpenWorkbench, settle_grid};
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource, SystemSet};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const CONTAINER_REACH: f32 = 8.0;

pub fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEffect {
    BlockEvent { at: BlockEntityKey, event: i32, value: i32 },
    ReplaceBlock { at: BlockEntityKey, block: BlockId },
    Sound { at: BlockEntityKey, name: &'static str, data: i32 },
}

#[derive(Clone, Copy)]
pub struct WindowHookContext<'a> {
    pub level: &'a Level,
    pub blocks: &'a BlockRegistry,
    pub open: &'a OpenWindow,
    pub opening: Option<OpeningFeedback>,
}

pub trait WindowBehavior: Send + Sync {
    fn window_id(&self) -> ContainerID;

    fn container_type(&self) -> ContainerType;

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize>;

    fn accepts(&self, items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool;

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol>;

    fn offer(&self, _items: &ItemRegistry, _open: &Inventory, _rename: Option<&str>, _creative: bool, _levels: i32) -> Option<CraftOffer> {
        None
    }

    fn data_packets(&self, _window: ContainerID, _state: &dyn BlockEntityState) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn resolve(&self, _level: &Level, _blocks: &BlockRegistry, dimension: DimensionId, position: IVec3, _viewer: Entity) -> Option<WindowSource> {
        Some(WindowSource::Block(BlockEntityKey::new(dimension, position)))
    }

    fn on_open(&self, _ctx: &WindowHookContext) -> Vec<WindowEffect> {
        Vec::new()
    }

    fn on_close(&self, _ctx: &WindowHookContext) -> Vec<WindowEffect> {
        Vec::new()
    }
}

#[derive(Resource, Default)]
pub struct WindowBehaviors {
    by_kind: HashMap<WindowKind, Arc<dyn WindowBehavior>>,
}

impl WindowBehaviors {
    pub fn register(&mut self, kind: WindowKind, behavior: Arc<dyn WindowBehavior>) {
        self.by_kind.insert(kind, behavior);
    }

    pub fn get(&self, kind: WindowKind) -> Option<&Arc<dyn WindowBehavior>> {
        self.by_kind.get(&kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowSource {
    Block(BlockEntityKey),
    Paired([BlockEntityKey; 2]),
    Player { owner: Entity, anchor: BlockEntityKey },
    Scratch(BlockEntityKey),
}

impl WindowSource {
    pub const fn paired(lead: BlockEntityKey, follower: BlockEntityKey) -> Self {
        Self::Paired([lead, follower])
    }

    pub fn keys(&self) -> &[BlockEntityKey] {
        match self {
            Self::Block(key) => std::slice::from_ref(key),
            Self::Paired(keys) => keys,
            Self::Player { .. } | Self::Scratch(_) => &[],
        }
    }

    pub fn anchor(&self) -> BlockEntityKey {
        match self {
            Self::Block(key) => *key,
            Self::Paired(keys) => keys[0],
            Self::Player { anchor, .. } | Self::Scratch(anchor) => *anchor,
        }
    }

    pub fn is_personal(&self) -> bool {
        matches!(self, Self::Player { .. } | Self::Scratch(_))
    }

    pub fn personal<P>(&self, ender_chest: Option<P>, scratch: Option<P>) -> Option<P> {
        match self {
            Self::Player { .. } => ender_chest,
            Self::Scratch(_) => scratch,
            Self::Block(_) | Self::Paired(_) => None,
        }
    }
}

pub fn window_inventory(source: &WindowSource, store: &ActiveBlockEntities, personal: Option<&Inventory>) -> Option<Inventory> {
    match source {
        WindowSource::Player { .. } | WindowSource::Scratch(_) => personal.cloned(),
        WindowSource::Block(key) => store.inventory(key).cloned(),
        WindowSource::Paired([lead, follower]) => Some(Inventory::joined(store.inventory(lead)?, store.inventory(follower)?)),
    }
}

pub fn commit_window_inventory(source: &WindowSource, store: &mut ActiveBlockEntities, personal: Option<&mut Inventory>, edited: Inventory) {
    match source {
        WindowSource::Player { .. } | WindowSource::Scratch(_) => {
            if let Some(personal) = personal {
                *personal = edited;
            }
        }
        WindowSource::Block(key) => {
            if let Some(inventory) = store.inventory_mut(key) {
                *inventory = edited;
            }
        }
        WindowSource::Paired([lead, follower]) => {
            let lead_size = store.inventory(lead).map_or(0, Inventory::size);
            let follower_size = store.inventory(follower).map_or(0, Inventory::size);
            if let Some(inventory) = store.inventory_mut(lead) {
                *inventory = edited.segment(0, lead_size);
            }
            if let Some(inventory) = store.inventory_mut(follower) {
                *inventory = edited.segment(lead_size, follower_size);
            }
        }
    }
}

pub fn note_edit(store: &mut ActiveBlockEntities, source: &WindowSource, editor: Entity) {
    for key in source.keys() {
        store.mark_edited(*key, editor);
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenWindow {
    pub source: WindowSource,
    pub window: ContainerID,
    pub kind: WindowKind,
}

impl OpenWindow {
    pub fn key(&self) -> BlockEntityKey {
        self.source.anchor()
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenWindowRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CancelWindowOpen {
    pub entity: Entity,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowClosed {
    pub entity: Entity,
    pub open: OpenWindow,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEventRequest {
    pub dimension_id: DimensionId,
    pub position: IVec3,
    pub event_type: i32,
    pub value: i32,
}

pub fn window_kind_at(level: &Level, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<WindowKind> {
    let block = level.get_block(dimension, position.into(), 0)?;
    blocks.component::<WindowComponent>(block).map(|component| component.window)
}

pub fn has_window(blocks: &BlockRegistry, block_id: BlockId) -> bool {
    blocks.component::<WindowComponent>(block_id).is_some()
}

#[derive(Clone, Copy)]
pub struct WindowEnv<'a> {
    pub entities: BlockEntityEnv<'a>,
    pub windows: &'a WindowBehaviors,
}

#[derive(Clone, Copy)]
pub struct Viewer<'a> {
    pub entity: Entity,
    pub transform: &'a Transform,
    pub ender_chest: Option<&'a Inventory>,
    pub scratch: Option<&'a Inventory>,
}

pub struct OpenedWindow {
    pub open: OpenWindow,
    pub effects: Vec<WindowEffect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowTarget {
    Window(OpenWindow),
    Workbench(OpenWorkbench),
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowOpened {
    pub entity: Entity,
    pub open: OpenWindow,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowForceClosed {
    pub entity: Entity,
    pub target: WindowTarget,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowRefreshRequest {
    pub viewer: Entity,
    pub open: OpenWindow,
    pub key: BlockEntityKey,
    pub slots: bool,
    pub progress: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowCloseRequested {
    pub entity: Entity,
    pub window: u32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CraftingGridChanged {
    pub entity: Entity,
    pub workbench: bool,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowStage {
    Review,
    Update,
    Notify,
}

fn hook_context<'a>(level: &'a Level, blocks: &'a BlockRegistry, open: &'a OpenWindow) -> WindowHookContext<'a> {
    let anchor = open.key();
    let opening = level
        .get_block(anchor.dimension, anchor.position.into(), 0)
        .and_then(|block| blocks.component::<WindowComponent>(block))
        .and_then(|component| component.opening);
    WindowHookContext { level, blocks, open, opening }
}

pub fn open_window(env: WindowEnv, store: &mut ActiveBlockEntities, viewer: Viewer, dimension: DimensionId, position: IVec3) -> Option<OpenedWindow> {
    if !within_reach(viewer.transform, position) {
        return None;
    }
    let (level, blocks) = (env.entities.level, env.entities.blocks);
    let kind = window_kind_at(level, blocks, dimension, position)?;
    let behavior = env.windows.get(kind)?;
    let source = behavior.resolve(level, blocks, dimension, position, viewer.entity)?;
    if !source.keys().iter().all(|key| store.activate(env.entities, *key)) {
        return None;
    }
    let open = OpenWindow {
        source,
        window: behavior.window_id(),
        kind,
    };

    window_inventory(&source, store, source.personal(viewer.ender_chest, viewer.scratch))?;
    for key in source.keys() {
        store.pin(*key);
    }
    let effects = behavior.on_open(&hook_context(level, blocks, &open));
    Some(OpenedWindow { open, effects })
}

pub fn is_reachable(level: &Level, blocks: &BlockRegistry, windows: &WindowBehaviors, transform: &Transform, view_dimension: DimensionId, dead: bool, viewer: Entity, open: &OpenWindow) -> bool {
    let anchor = open.key();
    !dead
        && view_dimension == anchor.dimension
        && within_reach(transform, anchor.position)
        && window_kind_at(level, blocks, anchor.dimension, anchor.position) == Some(open.kind)
        && windows
            .get(open.kind)
            .is_some_and(|behavior| behavior.resolve(level, blocks, anchor.dimension, anchor.position, viewer) == Some(open.source))
}

pub fn closing_effects(closing: &[WindowClosed], viewers: &[(Entity, OpenWindow)], level: &Level, blocks: &BlockRegistry, windows: &WindowBehaviors) -> Vec<WindowEffect> {
    if closing.is_empty() {
        return Vec::new();
    }
    let leaving: HashSet<Entity> = closing.iter().map(|message| message.entity).collect();
    let watched: HashSet<BlockEntityKey> = viewers.iter().filter(|(viewer, _)| !leaving.contains(viewer)).map(|(_, open)| open.key()).collect();
    let mut settled = HashSet::new();
    let mut effects = Vec::new();
    for message in closing {
        let anchor = message.open.key();
        if watched.contains(&anchor) || !settled.insert(anchor) {
            continue;
        }
        let Some(behavior) = windows.get(message.open.kind) else { continue };
        effects.extend(behavior.on_close(&hook_context(level, blocks, &message.open)));
    }
    effects
}

pub fn apply_effects(
    effects: Vec<WindowEffect>,
    level: &mut Level,
    events: &mut MessageWriter<BlockEventRequest>,
    updated: &mut MessageWriter<BlockUpdated>,
    sounds: &mut MessageWriter<LevelSoundRequest>,
) {
    for effect in effects {
        match effect {
            WindowEffect::BlockEvent { at, event, value } => {
                events.write(BlockEventRequest {
                    dimension_id: at.dimension,
                    position: at.position,
                    event_type: event,
                    value,
                });
            }
            WindowEffect::ReplaceBlock { at, block } => {
                level.set_block_keeping_entity(at.dimension, at.position.into(), 0, block, updated);
            }
            WindowEffect::Sound { at, name, data } => {
                sounds.write(LevelSoundRequest {
                    dimension: at.dimension,
                    name,
                    position: at.position.as_vec3() + Vec3::splat(0.5),
                    data,
                    source: None,
                });
            }
        }
    }
}

pub fn relay_refreshes(updates: &[BlockEntityUpdated], store: &ActiveBlockEntities, windows: &WindowBehaviors, viewers: &[(Entity, OpenWindow)]) -> Vec<WindowRefreshRequest> {
    if updates.is_empty() {
        return Vec::new();
    }
    let viewers_by_key = group_by_key(viewers.iter().flat_map(|(viewer, open)| open.source.keys().iter().map(|key| (*key, (*viewer, *open)))));
    let mut position: HashMap<Entity, usize> = HashMap::new();
    let mut refreshes: Vec<WindowRefreshRequest> = Vec::new();
    for update in updates {
        if store.state_of(&update.key).is_none() {
            continue;
        }
        for (viewer, open) in viewers_by_key.get(&update.key).into_iter().flatten() {
            if windows.get(open.kind).is_none() {
                continue;
            }
            let edited_by_viewer = update.editors.contains(viewer);
            let slots = (update.changed.items || (!edited_by_viewer && !update.editors.is_empty())) && window_inventory(&open.source, store, None).is_some();
            let progress = update.changed.progress;
            if !slots && !progress {
                continue;
            }
            let index = *position.entry(*viewer).or_insert_with(|| {
                refreshes.push(WindowRefreshRequest {
                    viewer: *viewer,
                    open: *open,
                    key: update.key,
                    slots: false,
                    progress: false,
                });
                refreshes.len() - 1
            });
            let refresh = &mut refreshes[index];
            if slots && !refresh.slots {
                refresh.slots = true;
            }
            if progress && !refresh.progress {
                refresh.progress = true;
                refresh.key = update.key;
            }
        }
    }
    refreshes
}

type Opening = (
    Entity,
    &'static Session,
    &'static Transform,
    &'static ChunkView,
    Has<Dead>,
    Has<OpenWorkbench>,
    Has<OpenWindow>,
    Option<&'static EnderChest>,
    Option<&'static WindowScratch>,
);

#[derive(SystemParam)]
pub struct OpenWindowsParams<'w, 's> {
    requests: MessageReader<'w, 's, OpenWindowRequest>,
    vetoes: MessageReader<'w, 's, CancelWindowOpen>,
    level: ResMut<'w, Level>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
    behaviors: Res<'w, BlockEntityBehaviors>,
    windows: Res<'w, WindowBehaviors>,
    store: ResMut<'w, ActiveBlockEntities>,
    players: Query<'w, 's, Opening>,
    commands: Commands<'w, 's>,
    inventory_writer: MessageWriter<'w, InventoryActivity>,
    events: MessageWriter<'w, BlockEventRequest>,
    updated: MessageWriter<'w, BlockUpdated>,
    sounds: MessageWriter<'w, LevelSoundRequest>,
    opened: MessageWriter<'w, WindowOpened>,
    watched: Query<'w, 's, &'static OpenWindow>,
}

pub fn open_windows(params: OpenWindowsParams) {
    let OpenWindowsParams {
        mut requests,
        mut vetoes,
        mut level,
        blocks,
        items,
        recipes,
        behaviors,
        windows,
        mut store,
        mut players,
        mut commands,
        mut inventory_writer,
        mut events,
        mut updated,
        mut sounds,
        mut opened,
        watched,
    } = params;
    let mut watched: HashSet<BlockEntityKey> = watched.iter().map(OpenWindow::key).collect();
    let vetoed: Vec<CancelWindowOpen> = vetoes.read().copied().collect();
    for request in requests.read() {
        if vetoed.contains(&CancelWindowOpen {
            entity: request.entity,
            position: request.position,
        }) {
            continue;
        }
        let Ok((entity, session, transform, view, dead, workbench_open, window_open, ender, scratch)) = players.get_mut(request.entity) else {
            continue;
        };
        let valid = !dead && !workbench_open && !window_open && session.get_state() == SessionState::Play && view.dimension == request.dimension;
        if !valid {
            continue;
        }
        let env = WindowEnv {
            entities: BlockEntityEnv {
                blocks: &blocks,
                items: &items,
                recipes: &recipes,
                level: &level,
                behaviors: &behaviors,
            },
            windows: &windows,
        };
        let viewer = Viewer {
            entity,
            transform,
            ender_chest: ender.map(|chest| &chest.0),
            scratch: scratch.map(|scratch| &scratch.0),
        };
        let Some(OpenedWindow { open, effects }) = open_window(env, &mut store, viewer, request.dimension, request.position) else {
            continue;
        };
        if watched.insert(open.key()) {
            apply_effects(effects, &mut level, &mut events, &mut updated, &mut sounds);
        }
        opened.write(WindowOpened { entity, open });
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryActivity::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type WindowViewer = (Entity, &'static Transform, &'static ChunkView, Has<Dead>, Option<&'static Gamemode>, &'static OpenWindow);

pub fn close_unreachable_windows(
    players: Query<WindowViewer>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    windows: Res<WindowBehaviors>,
    mut commands: Commands,
    mut closed: MessageWriter<WindowClosed>,
    mut forced: MessageWriter<WindowForceClosed>,
    mut inventory_writer: MessageWriter<InventoryActivity>,
) {
    for (entity, transform, view, dead, gamemode, open) in &players {
        let interacts = gamemode.is_none_or(Gamemode::allows_interaction);
        if interacts && is_reachable(&level, &blocks, &windows, transform, view.dimension, dead, entity, open) {
            continue;
        }
        forced.write(WindowForceClosed {
            entity,
            target: WindowTarget::Window(*open),
        });
        commands.entity(entity).remove::<OpenWindow>();
        closed.write(WindowClosed { entity, open: *open });
        inventory_writer.write(InventoryActivity::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub fn close_leaving_windows(mut quits: MessageReader<PlayerConnectionChanged>, viewers: Query<&OpenWindow>, mut closed: MessageWriter<WindowClosed>) {
    for message in quits.read() {
        let PlayerConnectionChanged::Quit { entity, .. } = message else { continue };
        let Ok(open) = viewers.get(*entity) else { continue };
        closed.write(WindowClosed { entity: *entity, open: *open });
    }
}

pub fn settle_closed_windows(
    mut reader: MessageReader<WindowClosed>,
    viewers: Query<(Entity, &OpenWindow)>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    windows: Res<WindowBehaviors>,
    mut events: MessageWriter<BlockEventRequest>,
    mut updated: MessageWriter<BlockUpdated>,
    mut sounds: MessageWriter<LevelSoundRequest>,
) {
    let closing: Vec<WindowClosed> = reader.read().copied().collect();
    if closing.is_empty() {
        return;
    }
    let viewers: Vec<(Entity, OpenWindow)> = viewers.iter().map(|(viewer, open)| (viewer, *open)).collect();
    let effects = closing_effects(&closing, &viewers, &level, &blocks, &windows);
    apply_effects(effects, &mut level, &mut events, &mut updated, &mut sounds);
}

pub fn settle_scratch(
    mut reader: MessageReader<WindowClosed>,
    items: Res<ItemRegistry>,
    mut players: Query<(&mut WindowScratch, &mut PlayerInventory)>,
    mut dropped: MessageWriter<InventoryActivity>,
    mut changed: MessageWriter<InventoryChanged>,
) {
    for message in reader.read().filter(|message| matches!(message.open.source, WindowSource::Scratch(_))) {
        let Ok((mut scratch, mut inventory)) = players.get_mut(message.entity) else {
            continue;
        };
        let returned = scratch.0.take_all();
        if returned.is_empty() {
            continue;
        }
        for stack in returned {
            if !inventory.main_mut().add(stack.clone(), items.max_stack_size(stack.id)) {
                dropped.write(InventoryActivity::Dropped {
                    entity: message.entity,
                    stack,
                    randomly: false,
                });
            }
        }
        changed.write(InventoryChanged { entity: message.entity });
    }
}

pub fn pin_open_windows(mut store: ResMut<ActiveBlockEntities>, open: Query<&OpenWindow>) {
    store.replace_pins(open.iter().flat_map(|open| open.source.keys().iter().copied()));
}

pub fn relay_window_updates(
    mut updates: MessageReader<BlockEntityUpdated>,
    store: Res<ActiveBlockEntities>,
    windows: Res<WindowBehaviors>,
    viewers: Query<(Entity, &OpenWindow)>,
    mut refreshes: MessageWriter<WindowRefreshRequest>,
) {
    let updates: Vec<BlockEntityUpdated> = updates.read().cloned().collect();
    if updates.is_empty() {
        return;
    }
    let viewers: Vec<(Entity, OpenWindow)> = viewers.iter().map(|(viewer, open)| (viewer, *open)).collect();
    for refresh in relay_refreshes(&updates, &store, &windows, &viewers) {
        refreshes.write(refresh);
    }
}

#[derive(SystemParam)]
pub struct CloseRequestParams<'w, 's> {
    requests: MessageReader<'w, 's, WindowCloseRequested>,
    items: Res<'w, ItemRegistry>,
    players: Query<'w, 's, (&'static mut PlayerInventory, Option<&'static OpenWorkbench>, Option<&'static OpenWindow>)>,
    commands: Commands<'w, 's>,
    messages: MessageWriter<'w, InventoryActivity>,
    closed: MessageWriter<'w, WindowClosed>,
    changed: MessageWriter<'w, InventoryChanged>,
    grid: MessageWriter<'w, CraftingGridChanged>,
}

pub fn handle_window_close_requests(params: CloseRequestParams) {
    let CloseRequestParams {
        mut requests,
        items,
        mut players,
        mut commands,
        mut messages,
        mut closed,
        mut changed,
        mut grid,
    } = params;
    for request in requests.read() {
        let Ok((mut inventory, workbench, window)) = players.get_mut(request.entity) else {
            continue;
        };
        let workbench_open = workbench.filter(|workbench| workbench.window.0 as u32 == request.window);
        if workbench_open.is_some() {
            commands.entity(request.entity).remove::<OpenWorkbench>();
        }
        if settle_grid(request.entity, &mut inventory, &items, &mut messages) {
            changed.write(InventoryChanged { entity: request.entity });
            grid.write(CraftingGridChanged {
                entity: request.entity,
                workbench: workbench_open.is_some(),
            });
        }

        if let Some(open) = window.filter(|window| window.window.0 as u32 == request.window) {
            commands.entity(request.entity).remove::<OpenWindow>();
            closed.write(WindowClosed { entity: request.entity, open: *open });
        }

        messages.write(InventoryActivity::Closed {
            entity: request.entity,
            container_id: request.window,
        });
    }
}

pub struct WindowPlugin;

impl Plugin for WindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowBehaviors>()
            .add_message::<crate::world::workbench::WorkbenchOpened>()
            .add_message::<OpenWindowRequest>()
            .add_message::<CancelWindowOpen>()
            .add_message::<WindowClosed>()
            .add_message::<BlockEventRequest>()
            .add_message::<WindowOpened>()
            .add_message::<WindowForceClosed>()
            .add_message::<WindowRefreshRequest>()
            .add_message::<WindowCloseRequested>()
            .add_message::<CraftingGridChanged>()
            .configure_sets(Players, (WindowStage::Review, WindowStage::Update, WindowStage::Notify).chain().in_set(PlayerStage::Act))
            .add_systems(
                Players,
                review_window_opens
                    .run_if(bevy_ecs::schedule::common_conditions::on_message::<OpenWindowRequest>)
                    .in_set(WindowStage::Review),
            )
            .add_systems(Blocks, pin_open_windows.before(BlockEntitySystems).in_set(BlockStage::Entities))
            .add_systems(
                Players,
                (
                    relay_window_updates,
                    close_leaving_windows,
                    close_unreachable_windows,
                    open_windows,
                    settle_closed_windows,
                    settle_scratch,
                )
                    .chain()
                    .in_set(WindowStage::Update),
            )
            .add_systems(Players, handle_window_close_requests.before(InventoryStage::Handle).in_set(PlayerStage::Request))
            .add_systems(
                Players,
                (
                    sync::send_window_refreshes,
                    sync::send_forced_closes,
                    sync::send_window_opened,
                    sync::send_workbench_opened,
                    sync::send_grid_changes,
                )
                    .chain()
                    .in_set(WindowStage::Notify),
            )
            .add_systems(Finish, (sync::send_block_events, sync::send_block_entity_data).in_set(FinishStage::Send));
    }
}

#[derive(bevy_ecs::prelude::EntityEvent, Clone, Debug)]
pub struct WindowOpenAttempt {
    #[event_target]
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(WindowOpenAttempt);

pub fn review_window_opens(world: &mut bevy_ecs::prelude::World, mut cursor: bevy_ecs::prelude::Local<bevy_ecs::message::MessageCursor<OpenWindowRequest>>) {
    let requests: Vec<OpenWindowRequest> = cursor.read(world.resource::<bevy_ecs::message::Messages<OpenWindowRequest>>()).copied().collect();
    for request in requests {
        let mut attempt = WindowOpenAttempt {
            entity: request.entity,
            dimension: request.dimension,
            position: request.position,
            cancelled: None,
        };
        world.trigger_ref(&mut attempt);
        if let Some(reason) = attempt.cancelled {
            world.write_message(CancelWindowOpen {
                entity: request.entity,
                position: request.position,
            });
            if let Some(reason) = reason {
                world.write_message(crate::chat::PlayerTextRequest { entity: request.entity, text: reason });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::block_entity_component::BlockEntityComponent;
    use crate::block_edit::tests::flat_level;
    use crate::world::block_entity::{Activation, BlockEntityBehavior, BlockEntityChanges, BlockEntityContext, BlockEntityOutcome};
    use bedrock::protocol::v662::packets::ContainerSetDataPacket;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;
    use glam::Vec3;
    use std::any::Any;

    const SLOT_MARK: i32 = 1;
    const DATA_MARK: i32 = 2;

    struct DummyState {
        slots: Inventory,
    }

    impl BlockEntityState for DummyState {
        fn tick(&mut self, _ctx: &BlockEntityContext) -> BlockEntityOutcome {
            BlockEntityOutcome::default()
        }

        fn is_active(&self) -> bool {
            false
        }

        fn to_nbt(&self, ctx: &BlockEntityContext) -> nbtx::Value {
            let base = ctx
                .blocks
                .component::<BlockEntityComponent>(ctx.block_id)
                .map_or_else(nbtx::Compound::new, |component| component.base_tag(ctx.position.x, ctx.position.y, ctx.position.z));
            nbtx::Value::Compound(base)
        }

        fn drops(&self) -> Vec<ItemStack> {
            Vec::new()
        }

        fn inventory(&self) -> Option<&Inventory> {
            Some(&self.slots)
        }

        fn inventory_mut(&mut self) -> Option<&mut Inventory> {
            Some(&mut self.slots)
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    struct DummyEntity;

    impl BlockEntityBehavior for DummyEntity {
        fn activation(&self) -> Activation {
            Activation::Always
        }

        fn create(&self, _nbt: Option<&nbtx::Value>, _ctx: &BlockEntityContext) -> Box<dyn BlockEntityState> {
            Box::new(DummyState { slots: Inventory::new(2) })
        }
    }

    fn marker(window: ContainerID, id: i32) -> BedrockProtocol {
        BedrockProtocol::ContainerSetDataPacket(ContainerSetDataPacket { container_id: window, id, value: 0 }.into())
    }

    struct DummyWindow;

    impl WindowBehavior for DummyWindow {
        fn window_id(&self) -> ContainerID {
            ContainerID(7)
        }

        fn container_type(&self) -> ContainerType {
            ContainerType::Container
        }

        fn slot_of(&self, _container: &ContainerEnumName, slot: usize) -> Option<usize> {
            Some(slot)
        }

        fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
            true
        }

        fn slot_packets(&self, window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
            vec![marker(window, SLOT_MARK)]
        }

        fn data_packets(&self, window: ContainerID, _state: &dyn BlockEntityState) -> Vec<BedrockProtocol> {
            vec![marker(window, DATA_MARK)]
        }

        fn on_open(&self, ctx: &WindowHookContext) -> Vec<WindowEffect> {
            vec![WindowEffect::BlockEvent {
                at: ctx.open.key(),
                event: 1,
                value: 1,
            }]
        }

        fn on_close(&self, ctx: &WindowHookContext) -> Vec<WindowEffect> {
            vec![WindowEffect::BlockEvent {
                at: ctx.open.key(),
                event: 1,
                value: 0,
            }]
        }
    }

    fn refreshed(refreshes: &[WindowRefreshRequest], viewer: Entity) -> Option<(bool, bool)> {
        refreshes.iter().find(|refresh| refresh.viewer == viewer).map(|refresh| (refresh.slots, refresh.progress))
    }

    struct Fixture {
        level: Level,
        blocks: BlockRegistry,
        items: ItemRegistry,
        recipes: RecipeRegistry,
        behaviors: BlockEntityBehaviors,
        windows: WindowBehaviors,
        store: ActiveBlockEntities,
    }

    const SPOT: IVec3 = IVec3::new(4, 10, 4);

    impl Fixture {
        fn new(register_window: bool) -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
            let recipes = RecipeRegistry::vanilla(&items);
            let mut level = flat_level(&blocks);
            let furnace = blocks.get_block_id("minecraft:furnace").unwrap();
            assert!(level.dimension_mut(DimensionId(0)).unwrap().set_block(SPOT.into(), 0, furnace));
            let mut behaviors = BlockEntityBehaviors::default();
            behaviors.register("Furnace", Arc::new(DummyEntity));
            let mut windows = WindowBehaviors::default();
            if register_window {
                windows.register(WindowKind::Furnace, Arc::new(DummyWindow));
            }
            Self {
                level,
                blocks,
                items,
                recipes,
                behaviors,
                windows,
                store: ActiveBlockEntities::default(),
            }
        }

        fn open(&mut self, transform: &Transform, position: IVec3) -> Option<OpenWindow> {
            self.open_with_effects(transform, position).map(|opened| opened.open)
        }

        fn open_with_effects(&mut self, transform: &Transform, position: IVec3) -> Option<OpenedWindow> {
            let env = WindowEnv {
                entities: BlockEntityEnv {
                    blocks: &self.blocks,
                    items: &self.items,
                    recipes: &self.recipes,
                    level: &self.level,
                    behaviors: &self.behaviors,
                },
                windows: &self.windows,
            };
            let viewer = Viewer {
                entity: Entity::PLACEHOLDER,
                transform,
                ender_chest: None,
                scratch: None,
            };
            open_window(env, &mut self.store, viewer, DimensionId(0), position)
        }
    }

    fn near() -> Transform {
        Transform::at(SPOT.as_vec3() + Vec3::new(0.5, 1.0, 0.5))
    }

    fn far() -> Transform {
        Transform::at(SPOT.as_vec3() + Vec3::new(50.0, 0.0, 0.0))
    }

    #[test]
    fn opening_resolves_the_block_entity_and_pins_it() {
        let mut fixture = Fixture::new(true);
        let open = fixture.open(&near(), SPOT).expect("opens");

        let key = BlockEntityKey::new(DimensionId(0), SPOT);
        assert_eq!(
            open,
            OpenWindow {
                source: WindowSource::Block(key),
                window: ContainerID(7),
                kind: WindowKind::Furnace
            }
        );
        assert!(fixture.store.contains(&key));
        assert!(fixture.store.is_pinned(&key));
    }

    #[test]
    fn opening_is_refused_when_out_of_reach_without_a_window_component_or_without_a_behavior() {
        let mut fixture = Fixture::new(true);
        assert!(fixture.open(&far(), SPOT).is_none());
        assert!(fixture.store.is_empty());

        let stone = IVec3::new(6, 10, 6);
        let id = fixture.blocks.get_block_id("minecraft:stone").unwrap();
        assert!(fixture.level.dimension_mut(DimensionId(0)).unwrap().set_block(stone.into(), 0, id));
        assert!(fixture.open(&Transform::at(stone.as_vec3()), stone).is_none());
        assert!(fixture.store.is_empty());

        let mut unregistered = Fixture::new(false);
        assert!(unregistered.open(&near(), SPOT).is_none());
        assert!(!unregistered.store.is_pinned(&BlockEntityKey::new(DimensionId(0), SPOT)));
    }

    #[test]
    fn closing_removes_the_pin_on_the_next_pin_pass() {
        let mut fixture = Fixture::new(true);
        let open = fixture.open(&near(), SPOT).unwrap();
        let key = open.key();

        let mut world = World::new();
        world.insert_resource(std::mem::take(&mut fixture.store));
        let viewer = world.spawn(open).id();
        world.run_system_once(pin_open_windows).unwrap();
        assert!(world.resource::<ActiveBlockEntities>().is_pinned(&key));

        world.entity_mut(viewer).remove::<OpenWindow>();
        world.run_system_once(pin_open_windows).unwrap();
        assert!(!world.resource::<ActiveBlockEntities>().is_pinned(&key));
    }

    #[test]
    fn a_window_is_unreachable_when_far_dead_in_another_dimension_or_its_block_is_gone() {
        let mut fixture = Fixture::new(true);
        let open = fixture.open(&near(), SPOT).unwrap();
        let reachable = |fixture: &Fixture, transform: &Transform, dimension: DimensionId, dead: bool| {
            is_reachable(&fixture.level, &fixture.blocks, &fixture.windows, transform, dimension, dead, Entity::PLACEHOLDER, &open)
        };

        assert!(reachable(&fixture, &near(), DimensionId(0), false));
        assert!(!reachable(&fixture, &far(), DimensionId(0), false));
        assert!(!reachable(&fixture, &near(), DimensionId(0), true));
        assert!(!reachable(&fixture, &near(), DimensionId(1), false));

        let air = fixture.blocks.air();
        assert!(fixture.level.dimension_mut(DimensionId(0)).unwrap().set_block(SPOT.into(), 0, air));
        assert!(!reachable(&fixture, &near(), DimensionId(0), false));
    }

    #[test]
    fn updates_are_relayed_once_to_each_viewer_of_the_block_entity_only() {
        let mut fixture = Fixture::new(true);
        let open = fixture.open(&near(), SPOT).unwrap();
        let mut world = World::new();
        let (first, second, other) = (world.spawn_empty().id(), world.spawn_empty().id(), world.spawn_empty().id());
        let elsewhere = OpenWindow {
            source: WindowSource::Block(BlockEntityKey::new(DimensionId(0), IVec3::new(9, 9, 9))),
            ..open
        };
        let viewers = [(first, open), (second, open), (other, elsewhere)];
        let update = BlockEntityUpdated {
            key: open.key(),
            changed: BlockEntityChanges { items: true, progress: true },
            editors: Vec::new(),
        };

        let refreshes = relay_refreshes(&[update], &fixture.store, &fixture.windows, &viewers);
        assert_eq!(refreshed(&refreshes, first), Some((true, true)));
        assert_eq!(refreshed(&refreshes, second), Some((true, true)));
        assert_eq!(refreshed(&refreshes, other), None);
        assert_eq!(refreshes.len(), 2);
    }

    #[test]
    fn a_viewer_who_made_the_edit_only_gets_the_changes_it_did_not_cause() {
        let mut fixture = Fixture::new(true);
        let open = fixture.open(&near(), SPOT).unwrap();
        let mut world = World::new();
        let (editor, watcher) = (world.spawn_empty().id(), world.spawn_empty().id());
        let update = BlockEntityUpdated {
            key: open.key(),
            changed: BlockEntityChanges::default(),
            editors: vec![editor],
        };

        let refreshes = relay_refreshes(&[update], &fixture.store, &fixture.windows, &[(editor, open), (watcher, open)]);
        assert_eq!(refreshed(&refreshes, editor), None);
        assert_eq!(refreshed(&refreshes, watcher), Some((true, false)));
    }

    #[test]
    fn opening_and_closing_run_the_hooks_once_per_settled_window() {
        let mut fixture = Fixture::new(true);
        let opened = fixture.open_with_effects(&near(), SPOT).unwrap();
        let key = opened.open.key();
        assert_eq!(opened.effects, vec![WindowEffect::BlockEvent { at: key, event: 1, value: 1 }]);

        let mut world = World::new();
        let (first, second) = (world.spawn_empty().id(), world.spawn_empty().id());
        let close = |entity| WindowClosed { entity, open: opened.open };
        let both = [(first, opened.open), (second, opened.open)];

        let still_watched = closing_effects(&[close(first)], &both, &fixture.level, &fixture.blocks, &fixture.windows);
        assert!(still_watched.is_empty());

        let last = closing_effects(&[close(first), close(second)], &both, &fixture.level, &fixture.blocks, &fixture.windows);
        assert_eq!(last, vec![WindowEffect::BlockEvent { at: key, event: 1, value: 0 }]);

        let alone = closing_effects(&[close(first)], &both[..1], &fixture.level, &fixture.blocks, &fixture.windows);
        assert_eq!(alone, last);
    }

    #[test]
    fn a_paired_source_anchors_on_its_lead_and_exposes_both_keys() {
        let lead = BlockEntityKey::new(DimensionId(0), IVec3::new(1, 2, 3));
        let follower = BlockEntityKey::new(DimensionId(0), IVec3::new(2, 2, 3));
        let source = WindowSource::paired(lead, follower);
        assert_eq!(source.anchor(), lead);
        assert_eq!(source.keys(), &[lead, follower]);
        assert!(!source.is_personal());
        assert_ne!(source, WindowSource::Block(lead));
    }

    #[test]
    fn a_player_source_has_no_block_entity_and_edits_the_personal_inventory() {
        let mut world = World::new();
        let owner = world.spawn_empty().id();
        let anchor = BlockEntityKey::new(DimensionId(0), SPOT);
        let source = WindowSource::Player { owner, anchor };
        assert_eq!(source.anchor(), anchor);
        assert!(source.keys().is_empty());
        assert!(source.is_personal());

        let mut store = ActiveBlockEntities::default();
        let mut personal = Inventory::new(3);
        assert_eq!(window_inventory(&source, &store, Some(&personal)).map(|inventory| inventory.size()), Some(3));
        assert!(window_inventory(&source, &store, None).is_none());
        let mut edited = Inventory::new(3);
        edited.set(1, ItemStack::air());
        commit_window_inventory(&source, &mut store, Some(&mut personal), edited);

        note_edit(&mut store, &source, owner);
        let mut fixture = Fixture::new(true);
        fixture.open(&near(), SPOT).unwrap();
        let block_source = WindowSource::Block(anchor);
        assert!(window_inventory(&block_source, &fixture.store, None).is_some());
    }

    fn close_world(window: u32, grid_item: bool) -> (World, Entity) {
        use crate::world::workbench::WORKBENCH_WINDOW;
        use bevy_ecs::message::Messages;
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.init_resource::<Messages<WindowCloseRequested>>();
        world.init_resource::<Messages<InventoryActivity>>();
        world.init_resource::<Messages<WindowClosed>>();
        world.init_resource::<Messages<InventoryChanged>>();
        world.init_resource::<Messages<CraftingGridChanged>>();
        let mut inventory = PlayerInventory::default();
        if grid_item {
            let stone = world.resource::<ItemRegistry>().get("minecraft:stone").expect("stone exists");
            inventory.craft_mut().set(
                0,
                ItemStack {
                    id: stone,
                    count: 1,
                    meta: 0,
                    block_runtime_id: 0,
                    data: None,
                },
            );
        }
        let open = OpenWorkbench {
            window: WORKBENCH_WINDOW,
            dimension: DimensionId(0),
            position: SPOT,
        };
        let player = world.spawn((inventory, open)).id();
        world.write_message(WindowCloseRequested { entity: player, window });
        world.run_system_once(handle_window_close_requests).expect("system runs");
        (world, player)
    }

    #[test]
    fn closing_a_workbench_returns_the_grid_and_reports_the_change() {
        use crate::world::workbench::WORKBENCH_WINDOW;
        use bevy_ecs::message::Messages;
        let (world, player) = close_world(WORKBENCH_WINDOW.0 as u32, true);
        assert!(world.get::<OpenWorkbench>(player).is_none());
        assert!(world.get::<PlayerInventory>(player).unwrap().craft().slots().iter().all(ItemStack::is_empty));
        let grid = world.resource::<Messages<CraftingGridChanged>>();
        assert_eq!(grid.len(), 1);
        assert!(grid.iter_current_update_messages().all(|message| message.workbench && message.entity == player));
        assert_eq!(world.resource::<Messages<InventoryChanged>>().len(), 1);
        let closed = world
            .resource::<Messages<InventoryActivity>>()
            .iter_current_update_messages()
            .any(|message| matches!(message, InventoryActivity::Closed { container_id, .. } if *container_id == WORKBENCH_WINDOW.0 as u32));
        assert!(closed);
    }

    fn scratch_world(full: bool) -> (World, Entity) {
        use bevy_ecs::message::Messages;
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.init_resource::<Messages<WindowClosed>>();
        world.init_resource::<Messages<InventoryActivity>>();
        world.init_resource::<Messages<InventoryChanged>>();
        let stone = world.resource::<ItemRegistry>().get("minecraft:stone").expect("stone exists");
        let mut scratch = WindowScratch::default();
        scratch.0.set(
            0,
            ItemStack {
                id: stone,
                count: 2,
                meta: 0,
                block_runtime_id: 0,
                data: None,
            },
        );
        let mut inventory = PlayerInventory::default();
        for slot in (0..crate::inventory::MAIN_SIZE).filter(|_| full) {
            inventory.main_mut().set(
                slot,
                ItemStack {
                    id: stone,
                    count: 64,
                    meta: 0,
                    block_runtime_id: 0,
                    data: None,
                },
            );
        }
        let player = world.spawn((scratch, inventory)).id();
        let open = OpenWindow {
            source: WindowSource::Scratch(BlockEntityKey::new(DimensionId(0), SPOT)),
            window: ContainerID(7),
            kind: WindowKind::Enchanting,
        };
        world.write_message(WindowClosed { entity: player, open });
        world.run_system_once(settle_scratch).expect("system runs");
        (world, player)
    }

    #[test]
    fn closing_a_scratch_window_returns_its_items_to_the_inventory() {
        use bevy_ecs::message::Messages;
        let (world, player) = scratch_world(false);
        assert!(world.get::<WindowScratch>(player).unwrap().0.slots().iter().all(ItemStack::is_empty));
        let returned: Vec<u16> = world
            .get::<PlayerInventory>(player)
            .unwrap()
            .main()
            .slots()
            .iter()
            .filter(|stack| !stack.is_empty())
            .map(|stack| stack.count)
            .collect();
        assert_eq!(returned, vec![2]);
        assert_eq!(world.resource::<Messages<InventoryChanged>>().len(), 1);
        assert!(world.resource::<Messages<InventoryActivity>>().is_empty());
    }

    #[test]
    fn scratch_items_that_do_not_fit_are_dropped() {
        use bevy_ecs::message::Messages;
        let (world, player) = scratch_world(true);
        assert!(world.get::<WindowScratch>(player).unwrap().0.slots().iter().all(ItemStack::is_empty));
        let dropped = world
            .resource::<Messages<InventoryActivity>>()
            .iter_current_update_messages()
            .filter(|message| matches!(message, InventoryActivity::Dropped { stack, .. } if stack.count == 2))
            .count();
        assert_eq!(dropped, 1);
    }

    #[test]
    fn closing_another_window_leaves_the_workbench_open_and_an_empty_grid_unreported() {
        let (world, player) = close_world(99, false);
        assert!(world.get::<OpenWorkbench>(player).is_some());
        assert!(world.resource::<bevy_ecs::message::Messages<CraftingGridChanged>>().is_empty());
    }
}
