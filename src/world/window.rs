use crate::Tick;
use crate::block::component::window_component::{OpeningFeedback, WindowComponent, WindowKind};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::BlockUpdatedMessage;
use crate::level::level::Level;
use crate::network::BedrockProtocol;
use crate::network::handler::inventory::InventoryMessage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::health::Dead;
use crate::player::inventory::{EnderChest, Inventory};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityBehaviors, BlockEntityEnv, BlockEntityKey, BlockEntityState, BlockEntitySystems, BlockEntityUpdated, group_by_key};
use crate::world::workbench::OpenWorkbench;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{BlockEventPacket, ContainerOpenPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const CONTAINER_REACH: f32 = 8.0;

pub(crate) fn within_reach(transform: &Transform, position: IVec3) -> bool {
    transform.position.distance_squared(position.as_vec3() + Vec3::splat(0.5)) <= CONTAINER_REACH * CONTAINER_REACH
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEffect {
    BlockEvent { at: BlockEntityKey, event: i32, value: i32 },
    ReplaceBlock { at: BlockEntityKey, block: i32 },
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

    fn accepts(&self, items: &ItemRegistry, slot: usize, stack: &ItemStack) -> bool;

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol>;

    fn data_packets(&self, _window: ContainerID, _state: &dyn BlockEntityState) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn resolve(&self, _level: &Level, _blocks: &BlockRegistry, dimension: i32, position: IVec3, _viewer: Entity) -> Option<WindowSource> {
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
}

impl WindowSource {
    pub const fn paired(lead: BlockEntityKey, follower: BlockEntityKey) -> Self {
        Self::Paired([lead, follower])
    }

    pub fn keys(&self) -> &[BlockEntityKey] {
        match self {
            Self::Block(key) => std::slice::from_ref(key),
            Self::Paired(keys) => keys,
            Self::Player { .. } => &[],
        }
    }

    pub fn anchor(&self) -> BlockEntityKey {
        match self {
            Self::Block(key) => *key,
            Self::Paired(keys) => keys[0],
            Self::Player { anchor, .. } => *anchor,
        }
    }

    pub fn is_personal(&self) -> bool {
        matches!(self, Self::Player { .. })
    }
}

pub fn window_inventory(source: &WindowSource, store: &ActiveBlockEntities, personal: Option<&Inventory>) -> Option<Inventory> {
    match source {
        WindowSource::Player { .. } => personal.cloned(),
        WindowSource::Block(key) => store.inventory(key).cloned(),
        WindowSource::Paired([lead, follower]) => Some(Inventory::joined(store.inventory(lead)?, store.inventory(follower)?)),
    }
}

pub fn commit_window_inventory(source: &WindowSource, store: &mut ActiveBlockEntities, personal: Option<&mut Inventory>, edited: Inventory) {
    match source {
        WindowSource::Player { .. } => {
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
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WindowClosedMessage {
    pub entity: Entity,
    pub open: OpenWindow,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEventMessage {
    pub dimension_id: i32,
    pub position: IVec3,
    pub event_type: i32,
    pub value: i32,
}

pub fn window_kind_at(level: &Level, blocks: &BlockRegistry, dimension: i32, position: IVec3) -> Option<WindowKind> {
    let block = level.get_block(dimension, position.x, position.y, position.z, 0)?;
    blocks.component::<WindowComponent>(block).map(|component| component.window)
}

pub fn has_window(blocks: &BlockRegistry, block_id: i32) -> bool {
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
    pub actor: &'a ActorId,
    pub personal: Option<&'a Inventory>,
}

pub struct OpenedWindow {
    pub open: OpenWindow,
    pub packets: Vec<BedrockProtocol>,
    pub effects: Vec<WindowEffect>,
}

fn hook_context<'a>(level: &'a Level, blocks: &'a BlockRegistry, open: &'a OpenWindow) -> WindowHookContext<'a> {
    let anchor = open.key();
    let opening = level
        .get_block(anchor.dimension, anchor.position.x, anchor.position.y, anchor.position.z, 0)
        .and_then(|block| blocks.component::<WindowComponent>(block))
        .and_then(|component| component.opening);
    WindowHookContext { level, blocks, open, opening }
}

pub fn open_window(env: WindowEnv, store: &mut ActiveBlockEntities, viewer: Viewer, dimension: i32, position: IVec3) -> Option<OpenedWindow> {
    if !within_reach(viewer.transform, position) {
        return None;
    }
    let (level, blocks) = (env.entities.level, env.entities.blocks);
    let kind = window_kind_at(level, blocks, dimension, position)?;
    let behavior = env.windows.get(kind)?;
    let source = behavior.resolve(level, blocks, dimension, position, viewer.entity)?;
    let anchor = source.anchor();
    if !source.keys().iter().all(|key| store.activate(env.entities, *key)) {
        return None;
    }
    let open = OpenWindow {
        source,
        window: behavior.window_id(),
        kind,
    };

    let inventory = window_inventory(&source, store, viewer.personal)?;
    let mut packets = vec![BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id: open.window,
            container_type: behavior.container_type(),
            position: NetworkBlockPosition {
                x: anchor.position.x,
                y: anchor.position.y,
                z: anchor.position.z,
            },
            target_actor_id: ActorUniqueID(viewer.actor.unique_id),
        }
        .into(),
    )];
    packets.extend(behavior.slot_packets(open.window, &inventory));
    if let Some(state) = store.state_of(&anchor) {
        packets.extend(behavior.data_packets(open.window, state));
    }
    for key in source.keys() {
        store.pin(*key);
    }
    let effects = behavior.on_open(&hook_context(level, blocks, &open));
    Some(OpenedWindow { open, packets, effects })
}

pub fn is_reachable(level: &Level, blocks: &BlockRegistry, windows: &WindowBehaviors, transform: &Transform, view_dimension: i32, dead: bool, viewer: Entity, open: &OpenWindow) -> bool {
    let anchor = open.key();
    !dead
        && view_dimension == anchor.dimension
        && within_reach(transform, anchor.position)
        && window_kind_at(level, blocks, anchor.dimension, anchor.position) == Some(open.kind)
        && windows
            .get(open.kind)
            .is_some_and(|behavior| behavior.resolve(level, blocks, anchor.dimension, anchor.position, viewer) == Some(open.source))
}

pub fn close_packet(windows: &WindowBehaviors, open: &OpenWindow) -> Option<BedrockProtocol> {
    let behavior = windows.get(open.kind)?;
    Some(BedrockProtocol::ContainerClosePacket(
        ContainerClosePacket {
            container_id: open.window,
            container_type: behavior.container_type(),
            server_initiated_close: true,
        }
        .into(),
    ))
}

pub fn closing_effects(closing: &[WindowClosedMessage], viewers: &[(Entity, OpenWindow)], level: &Level, blocks: &BlockRegistry, windows: &WindowBehaviors) -> Vec<WindowEffect> {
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

pub fn apply_effects(effects: Vec<WindowEffect>, level: &mut Level, events: &mut MessageWriter<BlockEventMessage>, updated: &mut MessageWriter<BlockUpdatedMessage>) {
    for effect in effects {
        match effect {
            WindowEffect::BlockEvent { at, event, value } => {
                events.write(BlockEventMessage {
                    dimension_id: at.dimension,
                    position: at.position,
                    event_type: event,
                    value,
                });
            }
            WindowEffect::ReplaceBlock { at, block } => {
                level.set_block_keeping_entity(at.dimension, at.position.x, at.position.y, at.position.z, 0, block, updated);
            }
        }
    }
}

pub fn relay_packets(updates: &[BlockEntityUpdated], store: &ActiveBlockEntities, windows: &WindowBehaviors, viewers: &[(Entity, OpenWindow)]) -> Vec<(Entity, BedrockProtocol)> {
    if updates.is_empty() {
        return Vec::new();
    }
    let viewers_by_key = group_by_key(viewers.iter().flat_map(|(viewer, open)| open.source.keys().iter().map(|key| (*key, (*viewer, *open)))));
    let mut slots_sent: HashSet<Entity> = HashSet::new();
    let mut progress_sent: HashSet<Entity> = HashSet::new();
    let mut packets = Vec::new();
    for update in updates {
        let Some(state) = store.state_of(&update.key) else { continue };
        for (viewer, open) in viewers_by_key.get(&update.key).into_iter().flatten() {
            let Some(behavior) = windows.get(open.kind) else { continue };
            let edited_by_viewer = update.editors.contains(viewer);
            if (update.changed.items || (!edited_by_viewer && !update.editors.is_empty()))
                && let Some(inventory) = window_inventory(&open.source, store, None)
                && slots_sent.insert(*viewer)
            {
                packets.extend(behavior.slot_packets(open.window, &inventory).into_iter().map(|packet| (*viewer, packet)));
            }
            if update.changed.progress && progress_sent.insert(*viewer) {
                packets.extend(behavior.data_packets(open.window, state).into_iter().map(|packet| (*viewer, packet)));
            }
        }
    }
    packets
}

pub fn send_all(session: &mut Session, packets: Vec<BedrockProtocol>) {
    for packet in packets {
        session.send(packet);
    }
}

type Opening = (
    Entity,
    &'static mut Session,
    &'static Transform,
    &'static ChunkView,
    &'static ActorId,
    Has<Dead>,
    Has<OpenWorkbench>,
    Has<OpenWindow>,
    Option<&'static EnderChest>,
);

#[derive(SystemParam)]
pub struct OpenWindowsParams<'w, 's> {
    requests: MessageReader<'w, 's, OpenWindowRequest>,
    level: ResMut<'w, Level>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    behaviors: Res<'w, BlockEntityBehaviors>,
    windows: Res<'w, WindowBehaviors>,
    store: ResMut<'w, ActiveBlockEntities>,
    players: Query<'w, 's, Opening>,
    commands: Commands<'w, 's>,
    inventory_writer: MessageWriter<'w, InventoryMessage>,
    events: MessageWriter<'w, BlockEventMessage>,
    updated: MessageWriter<'w, BlockUpdatedMessage>,
}

pub fn open_windows(params: OpenWindowsParams) {
    let OpenWindowsParams {
        mut requests,
        mut level,
        blocks,
        items,
        behaviors,
        windows,
        mut store,
        mut players,
        mut commands,
        mut inventory_writer,
        mut events,
        mut updated,
    } = params;
    for request in requests.read() {
        let Ok((entity, mut session, transform, view, actor, dead, workbench_open, window_open, ender)) = players.get_mut(request.entity) else {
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
                level: &level,
                behaviors: &behaviors,
            },
            windows: &windows,
        };
        let viewer = Viewer {
            entity,
            transform,
            actor,
            personal: ender.map(|chest| &chest.0),
        };
        let Some(OpenedWindow { open, packets, effects }) = open_window(env, &mut store, viewer, request.dimension, request.position) else {
            continue;
        };
        send_all(&mut session, packets);
        apply_effects(effects, &mut level, &mut events, &mut updated);
        commands.entity(entity).insert(open);
        inventory_writer.write(InventoryMessage::Opened {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

type WindowViewer = (Entity, &'static mut Session, &'static Transform, &'static ChunkView, Has<Dead>, &'static OpenWindow);

pub fn close_unreachable_windows(
    mut players: Query<WindowViewer>,
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    windows: Res<WindowBehaviors>,
    mut commands: Commands,
    mut closed: MessageWriter<WindowClosedMessage>,
    mut inventory_writer: MessageWriter<InventoryMessage>,
) {
    for (entity, mut session, transform, view, dead, open) in &mut players {
        if is_reachable(&level, &blocks, &windows, transform, view.dimension, dead, entity, open) {
            continue;
        }
        if let Some(packet) = close_packet(&windows, open) {
            session.send(packet);
        }
        commands.entity(entity).remove::<OpenWindow>();
        closed.write(WindowClosedMessage { entity, open: *open });
        inventory_writer.write(InventoryMessage::Closed {
            entity,
            container_id: open.window.0 as u32,
        });
    }
}

pub fn close_leaving_windows(mut quits: MessageReader<PlayerConnectionMessage>, viewers: Query<&OpenWindow>, mut closed: MessageWriter<WindowClosedMessage>) {
    for message in quits.read() {
        let PlayerConnectionMessage::Quit { entity, .. } = message else { continue };
        let Ok(open) = viewers.get(*entity) else { continue };
        closed.write(WindowClosedMessage { entity: *entity, open: *open });
    }
}

pub fn settle_closed_windows(
    mut reader: MessageReader<WindowClosedMessage>,
    viewers: Query<(Entity, &OpenWindow)>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    windows: Res<WindowBehaviors>,
    mut events: MessageWriter<BlockEventMessage>,
    mut updated: MessageWriter<BlockUpdatedMessage>,
) {
    let closing: Vec<WindowClosedMessage> = reader.read().copied().collect();
    if closing.is_empty() {
        return;
    }
    let viewers: Vec<(Entity, OpenWindow)> = viewers.iter().map(|(viewer, open)| (viewer, *open)).collect();
    let effects = closing_effects(&closing, &viewers, &level, &blocks, &windows);
    apply_effects(effects, &mut level, &mut events, &mut updated);
}

pub fn broadcast_block_events(mut reader: MessageReader<BlockEventMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }

            session.send(BedrockProtocol::BlockEventPacket(
                BlockEventPacket {
                    block_position: NetworkBlockPosition {
                        x: message.position.x,
                        y: message.position.y,
                        z: message.position.z,
                    },
                    event_type: message.event_type,
                    event_value: message.value,
                }
                .into(),
            ));
        }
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
    mut sessions: Query<&mut Session>,
) {
    let updates: Vec<BlockEntityUpdated> = updates.read().cloned().collect();
    if updates.is_empty() {
        return;
    }
    let viewers: Vec<(Entity, OpenWindow)> = viewers.iter().map(|(viewer, open)| (viewer, *open)).collect();
    for (viewer, packet) in relay_packets(&updates, &store, &windows, &viewers) {
        if let Ok(mut session) = sessions.get_mut(viewer) {
            session.send(packet);
        }
    }
}

pub struct WindowPlugin;

impl Plugin for WindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowBehaviors>()
            .add_message::<OpenWindowRequest>()
            .add_message::<WindowClosedMessage>()
            .add_message::<BlockEventMessage>()
            .add_systems(
                Tick,
                (
                    pin_open_windows.before(BlockEntitySystems),
                    (relay_window_updates, close_leaving_windows, close_unreachable_windows, open_windows, settle_closed_windows)
                        .chain()
                        .after(BlockEntitySystems),
                )
                    .in_set(GameSet::Actors),
            )
            .add_systems(Tick, broadcast_block_events.in_set(GameSet::Broadcast));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::block_entity_component::BlockEntityComponent;
    use crate::world::block::tests::flat_level;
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

        fn accepts(&self, _items: &ItemRegistry, _slot: usize, _stack: &ItemStack) -> bool {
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

    fn marks(packets: &[(Entity, BedrockProtocol)], viewer: Entity) -> Vec<i32> {
        packets
            .iter()
            .filter(|(target, _)| *target == viewer)
            .filter_map(|(_, packet)| match packet {
                BedrockProtocol::ContainerSetDataPacket(data) => Some(data.id),
                _ => None,
            })
            .collect()
    }

    struct Fixture {
        level: Level,
        blocks: BlockRegistry,
        items: ItemRegistry,
        behaviors: BlockEntityBehaviors,
        windows: WindowBehaviors,
        store: ActiveBlockEntities,
    }

    const SPOT: IVec3 = IVec3::new(4, 10, 4);

    impl Fixture {
        fn new(register_window: bool) -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
            let mut level = flat_level(&blocks);
            let furnace = blocks.get_block_id("minecraft:furnace").unwrap();
            assert!(level.dimension_mut(0).unwrap().set_block(SPOT.x, SPOT.y, SPOT.z, 0, furnace));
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
                behaviors,
                windows,
                store: ActiveBlockEntities::default(),
            }
        }

        fn open(&mut self, transform: &Transform, position: IVec3) -> Option<(OpenWindow, Vec<BedrockProtocol>)> {
            self.open_with_effects(transform, position).map(|opened| (opened.open, opened.packets))
        }

        fn open_with_effects(&mut self, transform: &Transform, position: IVec3) -> Option<OpenedWindow> {
            let env = WindowEnv {
                entities: BlockEntityEnv {
                    blocks: &self.blocks,
                    items: &self.items,
                    level: &self.level,
                    behaviors: &self.behaviors,
                },
                windows: &self.windows,
            };
            let actor = ActorId { unique_id: 1, runtime_id: 1 };
            let viewer = Viewer {
                entity: Entity::PLACEHOLDER,
                transform,
                actor: &actor,
                personal: None,
            };
            open_window(env, &mut self.store, viewer, 0, position)
        }
    }

    fn near() -> Transform {
        Transform::at(SPOT.as_vec3() + Vec3::new(0.5, 1.0, 0.5))
    }

    fn far() -> Transform {
        Transform::at(SPOT.as_vec3() + Vec3::new(50.0, 0.0, 0.0))
    }

    #[test]
    fn opening_resolves_the_block_entity_pins_it_and_sends_the_open_packets() {
        let mut fixture = Fixture::new(true);
        let (open, packets) = fixture.open(&near(), SPOT).expect("opens");

        let key = BlockEntityKey::new(0, SPOT);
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
        assert!(matches!(packets[0], BedrockProtocol::ContainerOpenPacket(_)));
        assert_eq!(packets.len(), 3);
    }

    #[test]
    fn opening_is_refused_when_out_of_reach_without_a_window_component_or_without_a_behavior() {
        let mut fixture = Fixture::new(true);
        assert!(fixture.open(&far(), SPOT).is_none());
        assert!(fixture.store.is_empty());

        let stone = IVec3::new(6, 10, 6);
        let id = fixture.blocks.get_block_id("minecraft:stone").unwrap();
        assert!(fixture.level.dimension_mut(0).unwrap().set_block(stone.x, stone.y, stone.z, 0, id));
        assert!(fixture.open(&Transform::at(stone.as_vec3()), stone).is_none());
        assert!(fixture.store.is_empty());

        let mut unregistered = Fixture::new(false);
        assert!(unregistered.open(&near(), SPOT).is_none());
        assert!(!unregistered.store.is_pinned(&BlockEntityKey::new(0, SPOT)));
    }

    #[test]
    fn closing_removes_the_pin_on_the_next_pin_pass() {
        let mut fixture = Fixture::new(true);
        let (open, _) = fixture.open(&near(), SPOT).unwrap();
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
        let (open, _) = fixture.open(&near(), SPOT).unwrap();
        let reachable = |fixture: &Fixture, transform: &Transform, dimension: i32, dead: bool| {
            is_reachable(&fixture.level, &fixture.blocks, &fixture.windows, transform, dimension, dead, Entity::PLACEHOLDER, &open)
        };

        assert!(reachable(&fixture, &near(), 0, false));
        assert!(!reachable(&fixture, &far(), 0, false));
        assert!(!reachable(&fixture, &near(), 0, true));
        assert!(!reachable(&fixture, &near(), 1, false));

        let air = fixture.blocks.get_block_id("minecraft:air").unwrap();
        assert!(fixture.level.dimension_mut(0).unwrap().set_block(SPOT.x, SPOT.y, SPOT.z, 0, air));
        assert!(!reachable(&fixture, &near(), 0, false));
        assert!(close_packet(&fixture.windows, &open).is_some());
    }

    #[test]
    fn updates_are_relayed_once_to_each_viewer_of_the_block_entity_only() {
        let mut fixture = Fixture::new(true);
        let (open, _) = fixture.open(&near(), SPOT).unwrap();
        let mut world = World::new();
        let (first, second, other) = (world.spawn_empty().id(), world.spawn_empty().id(), world.spawn_empty().id());
        let elsewhere = OpenWindow {
            source: WindowSource::Block(BlockEntityKey::new(0, IVec3::new(9, 9, 9))),
            ..open
        };
        let viewers = [(first, open), (second, open), (other, elsewhere)];
        let update = BlockEntityUpdated {
            key: open.key(),
            changed: BlockEntityChanges { items: true, progress: true },
            editors: Vec::new(),
        };

        let packets = relay_packets(&[update], &fixture.store, &fixture.windows, &viewers);
        assert_eq!(marks(&packets, first), vec![SLOT_MARK, DATA_MARK]);
        assert_eq!(marks(&packets, second), vec![SLOT_MARK, DATA_MARK]);
        assert!(marks(&packets, other).is_empty());
        assert_eq!(packets.len(), 4);
    }

    #[test]
    fn a_viewer_who_made_the_edit_only_gets_the_changes_it_did_not_cause() {
        let mut fixture = Fixture::new(true);
        let (open, _) = fixture.open(&near(), SPOT).unwrap();
        let mut world = World::new();
        let (editor, watcher) = (world.spawn_empty().id(), world.spawn_empty().id());
        let update = BlockEntityUpdated {
            key: open.key(),
            changed: BlockEntityChanges::default(),
            editors: vec![editor],
        };

        let packets = relay_packets(&[update], &fixture.store, &fixture.windows, &[(editor, open), (watcher, open)]);
        assert!(marks(&packets, editor).is_empty());
        assert_eq!(marks(&packets, watcher), vec![SLOT_MARK]);
    }

    #[test]
    fn opening_and_closing_run_the_hooks_once_per_settled_window() {
        let mut fixture = Fixture::new(true);
        let opened = fixture.open_with_effects(&near(), SPOT).unwrap();
        let key = opened.open.key();
        assert_eq!(opened.effects, vec![WindowEffect::BlockEvent { at: key, event: 1, value: 1 }]);

        let mut world = World::new();
        let (first, second) = (world.spawn_empty().id(), world.spawn_empty().id());
        let close = |entity| WindowClosedMessage { entity, open: opened.open };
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
        let lead = BlockEntityKey::new(0, IVec3::new(1, 2, 3));
        let follower = BlockEntityKey::new(0, IVec3::new(2, 2, 3));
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
        let anchor = BlockEntityKey::new(0, SPOT);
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
}
