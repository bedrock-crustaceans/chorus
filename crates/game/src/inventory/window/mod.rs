pub mod sync;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

use crate::block::BlockId;
use crate::block::component::window_component::WindowKind;
use crate::chat::PlayerTextRequest;
use crate::inventory::block_window;
use crate::inventory::{CraftOffer, Inventory, InventoryActivity, InventoryStage, PlayerInventory, UI_CRAFTING, UI_CURSOR, UI_LARGE_GRID};
use crate::item::item_stack::ItemStack;
use crate::level::{BlockUpdated, DimensionId, LevelSoundRequest};
use crate::level::{DimensionAccessMut, DimensionsMut};
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::protocol::BedrockProtocol;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::{Finish, FinishStage, PlayerStage, Players};
use crate::world::block_entity::BlockEntityKey;
use atomicow::CowArc;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageCursor, MessageReader, MessageWriter, Messages};
use bevy_ecs::prelude::{Component, Entity, EntityEvent, In, IntoScheduleConfigs, Local, Query, Resource, SystemSet, With, Without, World};
use bevy_ecs::system::RunSystemOnce;
use glam::Vec3;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use tracing::warn;

const FIRST_WINDOW_ID: i8 = 1;
const LAST_WINDOW_ID: i8 = 99;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowEffect {
    BlockEvent { at: BlockEntityKey, event: i32, value: i32 },
    ReplaceBlock { at: BlockEntityKey, block: BlockId },
    Sound { at: BlockEntityKey, name: CowArc<'static, str>, data: i32 },
    Viewers { at: BlockEntityKey, viewers: usize },
}

pub trait WindowBehavior: Send + Sync {
    fn container_type(&self) -> ContainerType;

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize>;

    fn ui_slots(&self) -> &'static [Range<usize>] {
        &[]
    }

    fn large_grid(&self) -> bool {
        self.ui_slots().iter().any(|range| range.start <= UI_LARGE_GRID.start && UI_LARGE_GRID.end <= range.end)
    }

    fn accepts(&self, items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool;

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol>;

    fn ui_packets(&self, _window: ContainerID, _ui: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn offer(&self, _items: &ItemRegistry, _ui: &Inventory, _rename: Option<&str>, _creative: bool, _levels: i32) -> Option<CraftOffer> {
        None
    }

    fn data_packets(&self, _world: &World, _window: Entity) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool;

    fn is_valid(&self, world: &World, window: Entity) -> bool;

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory>;

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory);

    fn effects(&self, _world: &World, _window: Entity, _open: bool) -> Vec<WindowEffect> {
        Vec::new()
    }

    fn co_viewers(&self, _world: &World, _window: Entity) -> Vec<Entity> {
        Vec::new()
    }

    fn viewing(&self, _world: &World, _window: Entity, _viewers: usize) -> Vec<WindowEffect> {
        Vec::new()
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol>;

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol>;
}

#[derive(Resource, Default)]
pub struct WindowBehaviors {
    by_kind: HashMap<WindowKind, Arc<dyn WindowBehavior>>,
}

impl WindowBehaviors {
    pub fn register(&mut self, kind: WindowKind, behavior: Arc<dyn WindowBehavior>) {
        self.by_kind.insert(kind, behavior);
    }

    pub fn get(&self, kind: &WindowKind) -> Option<&Arc<dyn WindowBehavior>> {
        self.by_kind.get(kind)
    }
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub kind: WindowKind,
    pub id: ContainerID,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = OpenWindows)]
pub struct WindowOf(pub Entity);

#[derive(Component, Debug, PartialEq, Eq)]
#[relationship_target(relationship = WindowOf, linked_spawn)]
pub struct OpenWindows(Vec<Entity>);

impl OpenWindows {
    pub fn current(&self) -> Option<Entity> {
        self.0.first().copied()
    }
}

#[derive(Component, Clone, Copy, Debug)]
struct WindowCounter(i8);

#[derive(Component, Clone, Copy, Debug)]
struct OpenedIn(DimensionId);

#[derive(Component)]
pub(crate) struct Closing;

#[derive(Component)]
struct WindowSettled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCloseCause {
    Player,
    Unreachable,
    Disconnected,
    Dead,
    DimensionChanged,
}

#[derive(Message, Clone, Debug)]
pub struct WindowOpened {
    pub viewer: Entity,
    pub window: Entity,
    pub kind: WindowKind,
    pub id: ContainerID,
}

#[derive(Message, Clone, Debug)]
pub struct WindowClosed {
    pub viewer: Entity,
    pub window: Entity,
    pub kind: WindowKind,
    pub id: ContainerID,
    pub cause: WindowCloseCause,
}

#[derive(Message, Clone, Debug)]
pub struct ContainerChanged {
    pub viewer: Entity,
    pub window: Entity,
    pub slots: Vec<usize>,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowRefreshRequest {
    pub viewer: Entity,
    pub window: Entity,
    pub slots: bool,
    pub progress: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowCloseRequest {
    pub entity: Entity,
    pub window: u32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CraftingGridChanged {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerViewed {
    pub dimension_id: DimensionId,
    pub position: glam::IVec3,
    pub viewers: usize,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEventRequest {
    pub dimension_id: DimensionId,
    pub position: glam::IVec3,
    pub event_type: i32,
    pub value: i32,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowStage {
    Update,
    Notify,
    Cleanup,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct WindowOpenAttempt {
    #[event_target]
    pub viewer: Entity,
    pub kind: WindowKind,
    pub window: Entity,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(WindowOpenAttempt);

pub(crate) fn behavior_of(world: &World, kind: &WindowKind) -> Option<Arc<dyn WindowBehavior>> {
    world.resource::<WindowBehaviors>().get(kind).cloned()
}

pub(crate) fn window_behavior(world: &World, window: Entity) -> Option<Arc<dyn WindowBehavior>> {
    behavior_of(world, &world.get::<Window>(window)?.kind)
}

pub fn current_window(world: &World, viewer: Entity) -> Option<Entity> {
    world.get::<OpenWindows>(viewer).and_then(OpenWindows::current)
}

pub fn large_grid_of(windows: &WindowBehaviors, open: &Query<&Window>, viewer_windows: Option<&OpenWindows>) -> bool {
    viewer_windows
        .and_then(OpenWindows::current)
        .and_then(|window| open.get(window).ok())
        .and_then(|window| windows.get(&window.kind))
        .is_some_and(|behavior| behavior.large_grid())
}

pub(crate) fn read_messages<T: Message + Clone>(world: &World, cursor: &mut MessageCursor<T>) -> Vec<T> {
    cursor.read(world.resource::<Messages<T>>()).cloned().collect()
}

fn allocate_id(world: &mut World, viewer: Entity) -> ContainerID {
    let next = world
        .get::<WindowCounter>(viewer)
        .map_or(FIRST_WINDOW_ID, |last| if last.0 + 1 > LAST_WINDOW_ID { FIRST_WINDOW_ID } else { last.0 + 1 });
    world.entity_mut(viewer).insert(WindowCounter(next));
    ContainerID(next)
}

fn live_co_viewers(world: &World, behavior: &dyn WindowBehavior, window: Entity) -> Vec<Entity> {
    behavior
        .co_viewers(world, window)
        .into_iter()
        .filter(|other| !world.entity(*other).contains::<WindowSettled>())
        .collect()
}

fn apply_effects(
    In(effects): In<Vec<WindowEffect>>,
    mut level: DimensionsMut,
    mut events: MessageWriter<BlockEventRequest>,
    mut viewed: MessageWriter<ContainerViewed>,
    mut updated: MessageWriter<BlockUpdated>,
    mut sounds: MessageWriter<LevelSoundRequest>,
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
            WindowEffect::Viewers { at, viewers } => {
                viewed.write(ContainerViewed {
                    dimension_id: at.dimension,
                    position: at.position,
                    viewers,
                });
            }
            WindowEffect::ReplaceBlock { at, block } => {
                level.set_block(at.dimension, at.position.into(), 0, block, &mut updated);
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

fn run_effects(world: &mut World, effects: Vec<WindowEffect>) {
    if effects.is_empty() {
        return;
    }
    if let Err(error) = world.run_system_once_with(apply_effects, effects) {
        warn!("window effects not applied: {error:?}");
    }
}

pub fn open_window(world: &mut World, viewer: Entity, kind: WindowKind, init: impl FnOnce(&mut bevy_ecs::world::EntityWorldMut)) -> Option<Entity> {
    let entity = world.get_entity(viewer).ok()?;
    let ready = !entity.contains::<Dead>() && !entity.contains::<OpenWindows>() && entity.get::<Session>().is_some_and(|session| session.get_state() == SessionState::Play);
    let dimension = entity.get::<ChunkView>()?.dimension();
    if !ready {
        return None;
    }
    let behavior = behavior_of(world, &kind)?;
    let id = allocate_id(world, viewer);
    let window = world.spawn((Window { kind: kind.clone(), id }, WindowOf(viewer), OpenedIn(dimension))).id();
    init(&mut world.entity_mut(window));
    if !behavior.open(world, window) {
        world.despawn(window);
        return None;
    }
    let mut attempt = WindowOpenAttempt {
        viewer,
        kind: kind.clone(),
        window,
        cancelled: None,
    };
    world.trigger_ref(&mut attempt);
    if let Some(reason) = attempt.cancelled {
        world.despawn(window);
        if let Some(text) = reason {
            world.write_message(PlayerTextRequest { entity: viewer, text });
        }
        return None;
    }
    let others = live_co_viewers(world, &*behavior, window).len();
    if others == 0 {
        let effects = behavior.effects(world, window, true);
        run_effects(world, effects);
    }
    let effects = behavior.viewing(world, window, others + 1);
    run_effects(world, effects);
    world.write_message(WindowOpened { viewer, window, kind, id });
    world.write_message(InventoryActivity::Opened {
        entity: viewer,
        container_id: id.0 as u32,
    });
    Some(window)
}

fn begin_close(world: &mut World, window: Entity, cause: WindowCloseCause) -> bool {
    let (Some(Window { kind, id }), Some(&WindowOf(viewer))) = (world.get::<Window>(window).cloned(), world.get::<WindowOf>(window)) else {
        return false;
    };
    if world.entity(window).contains::<Closing>() {
        return false;
    }
    world.entity_mut(window).insert(Closing);
    world.write_message(WindowClosed { viewer, window, kind, id, cause });
    true
}

fn close_cause(world: &World, window: Entity, viewer: Entity) -> Option<WindowCloseCause> {
    let viewer_entity = world.entity(viewer);
    if viewer_entity.contains::<Dead>() {
        return Some(WindowCloseCause::Dead);
    }
    let opened_in = world.get::<OpenedIn>(window)?.0;
    if viewer_entity.get::<ChunkView>().is_some_and(|view| view.dimension() != opened_in) {
        return Some(WindowCloseCause::DimensionChanged);
    }
    if !viewer_entity.get::<Gamemode>().is_none_or(Gamemode::allows_interaction) {
        return Some(WindowCloseCause::Unreachable);
    }
    let valid = window_behavior(world, window).is_some_and(|behavior| behavior.is_valid(world, window));
    (!valid).then_some(WindowCloseCause::Unreachable)
}

pub fn close_leaving_windows(world: &mut World, mut cursor: Local<MessageCursor<PlayerConnectionChanged>>) {
    for message in read_messages(world, &mut cursor) {
        let PlayerConnectionChanged::Quit { entity, .. } = message else { continue };
        if let Some(window) = current_window(world, entity) {
            begin_close(world, window, WindowCloseCause::Disconnected);
        }
    }
}

pub fn close_invalid_windows(world: &mut World) {
    let open: Vec<(Entity, Entity)> = world
        .query_filtered::<(Entity, &WindowOf), Without<Closing>>()
        .iter(world)
        .map(|(window, viewer)| (window, viewer.0))
        .collect();
    for (window, viewer) in open {
        let Some(cause) = close_cause(world, window, viewer) else { continue };
        if begin_close(world, window, cause) {
            world.write_message(InventoryActivity::Closed {
                entity: viewer,
                container_id: world.get::<Window>(window).map_or(0, |open| open.id.0 as u32),
            });
        }
    }
}

pub fn settle_closed_windows(world: &mut World, mut cursor: Local<MessageCursor<WindowClosed>>) {
    for message in read_messages(world, &mut cursor) {
        let Some(behavior) = behavior_of(world, &message.kind) else { continue };
        if world.get_entity(message.window).is_err() {
            continue;
        }
        let others = live_co_viewers(world, &*behavior, message.window).len();
        if others == 0 {
            let effects = behavior.effects(world, message.window, false);
            run_effects(world, effects);
        }
        let effects = behavior.viewing(world, message.window, others);
        run_effects(world, effects);
        world.entity_mut(message.window).insert(WindowSettled);
    }
}

pub fn despawn_closed_windows(world: &mut World) {
    let closing: Vec<Entity> = world.query_filtered::<Entity, With<Closing>>().iter(world).collect();
    for window in closing {
        world.despawn(window);
    }
}

pub struct UiReturn {
    pub dropped: Vec<ItemStack>,
    pub changed: bool,
    pub grid_held: bool,
}

pub fn return_ui(inventory: &mut PlayerInventory, ui_slots: &[Range<usize>], items: &ItemRegistry) -> UiReturn {
    let grid_held = inventory.ui().slots()[UI_CRAFTING].iter().any(|stack| !stack.is_empty());
    let returned: Vec<ItemStack> = ui_slots
        .iter()
        .cloned()
        .chain([UI_CRAFTING, UI_CURSOR..UI_CURSOR + 1])
        .flat_map(|range| inventory.ui_mut().take_range(range))
        .collect();
    let changed = !returned.is_empty();
    let dropped = returned.into_iter().filter(|stack| !inventory.main_mut().add(stack.clone(), items.max_stack_size(stack.id))).collect();
    UiReturn {
        dropped,
        changed,
        grid_held: grid_held && changed,
    }
}

pub fn settle_ui(
    entity: Entity,
    inventory: &mut PlayerInventory,
    ui_slots: &[Range<usize>],
    items: &ItemRegistry,
    dropped: &mut MessageWriter<InventoryActivity>,
    grid: &mut MessageWriter<CraftingGridChanged>,
) {
    let returned = return_ui(inventory, ui_slots, items);
    if !returned.changed {
        return;
    }
    for stack in returned.dropped {
        dropped.write(InventoryActivity::Dropped { entity, stack, randomly: false });
    }
    if returned.grid_held {
        grid.write(CraftingGridChanged { entity });
    }
}

pub fn settle_closed_ui(
    mut reader: MessageReader<WindowClosed>,
    items: bevy_ecs::prelude::Res<ItemRegistry>,
    windows: bevy_ecs::prelude::Res<WindowBehaviors>,
    mut players: Query<&mut PlayerInventory>,
    mut dropped: MessageWriter<InventoryActivity>,
    mut grid: MessageWriter<CraftingGridChanged>,
) {
    for message in reader.read() {
        let Ok(mut inventory) = players.get_mut(message.viewer) else {
            continue;
        };
        let ui_slots = windows.get(&message.kind).map_or(&[][..], |behavior| behavior.ui_slots());
        settle_ui(message.viewer, &mut inventory, ui_slots, &items, &mut dropped, &mut grid);
    }
}

pub fn handle_window_close_requests(world: &mut World, mut cursor: Local<MessageCursor<WindowCloseRequest>>) {
    for request in read_messages(world, &mut cursor) {
        close_by_viewer(world, request.entity, request.window);
    }
}

pub(crate) fn close_by_viewer(world: &mut World, viewer: Entity, window_id: u32) {
    if world.get::<PlayerInventory>(viewer).is_none() {
        return;
    }
    let window = current_window(world, viewer).filter(|window| world.get::<Window>(*window).is_some_and(|open| open.id.0 as u32 == window_id));
    match window {
        Some(window) => {
            begin_close(world, window, WindowCloseCause::Player);
        }
        None => settle_unowned_ui(world, viewer),
    }
    world.write_message(InventoryActivity::Closed {
        entity: viewer,
        container_id: window_id,
    });
}

fn settle_unowned_ui(world: &mut World, viewer: Entity) {
    let returned = world.resource_scope(|world, items: bevy_ecs::prelude::Mut<ItemRegistry>| {
        let mut inventory = world.get_mut::<PlayerInventory>(viewer)?;
        Some(return_ui(&mut inventory, &[], &items))
    });
    let Some(returned) = returned else { return };
    if !returned.changed {
        return;
    }
    for stack in returned.dropped {
        world.write_message(InventoryActivity::Dropped {
            entity: viewer,
            stack,
            randomly: false,
        });
    }
    if returned.grid_held {
        world.write_message(CraftingGridChanged { entity: viewer });
    }
}

pub struct WindowPlugin;

impl Plugin for WindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowBehaviors>()
            .add_message::<block_window::BlockWindowRequest>()
            .add_message::<WindowClosed>()
            .add_message::<ContainerChanged>()
            .add_plugins(crate::inventory::virtual_container::VirtualContainerPlugin)
            .add_message::<BlockEventRequest>()
            .add_message::<ContainerViewed>()
            .add_message::<WindowOpened>()
            .add_message::<WindowRefreshRequest>()
            .add_message::<WindowCloseRequest>()
            .add_message::<CraftingGridChanged>()
            .configure_sets(Players, (WindowStage::Update, WindowStage::Notify, WindowStage::Cleanup).chain().in_set(PlayerStage::Act))
            .add_systems(
                Players,
                (close_leaving_windows, close_invalid_windows, block_window::open_block_windows, settle_closed_windows, settle_closed_ui)
                    .chain()
                    .in_set(WindowStage::Update),
            )
            .add_systems(Players, handle_window_close_requests.before(InventoryStage::Handle).in_set(PlayerStage::Request))
            .add_systems(
                Players,
                (sync::send_window_refreshes, sync::send_forced_closes, sync::send_window_opened, sync::send_grid_changes)
                    .chain()
                    .in_set(WindowStage::Notify),
            )
            .add_systems(Players, despawn_closed_windows.in_set(WindowStage::Cleanup))
            .add_systems(Finish, (sync::send_block_events, sync::send_changed_block_entities).in_set(FinishStage::Send));
    }
}
