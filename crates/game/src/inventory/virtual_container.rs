use crate::block::component::window_component::WindowKind;
use crate::inventory::Inventory;
use crate::inventory::window::sync::{self, send_packets};
use crate::inventory::window::{
    Closing, Window, WindowBehavior, WindowBehaviors, WindowOf, WindowStage, close_by_viewer, close_invalid_windows, current_window, open_window, read_messages, settle_closed_windows,
};
use crate::item::item_stack::ItemStack;
use crate::network::session::Session;
use crate::protocol::{BedrockProtocol, PacketReceived, PacketRoutingAppExt};
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::Players;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::{ContainerEnumName, ContainerType};
use bedrock::protocol::v2259::packets::{VirtualContainerCloseCause, VirtualContainerCloseKind, VirtualContainerClosePacket, VirtualContainerOpenPacket};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageCursor, Messages};
use bevy_ecs::prelude::{Changed, Component, Entity, IntoScheduleConfigs, Local, Query, Without, World};
use std::sync::Arc;

pub const VIRTUAL_CONTAINER: WindowKind = WindowKind::new("chorus:virtual_container");
pub const MIN_SLOTS: usize = 1;
pub const MAX_SLOTS: usize = 54;
pub const MAX_TITLE_BYTES: usize = 256;
const MAX_REFUSALS: u8 = 20;

#[derive(Component, Clone)]
pub struct VirtualContainer {
    pub title: String,
    pub inventory: Inventory,
}

impl VirtualContainer {
    pub fn new(title: impl Into<String>, size: usize) -> Self {
        Self {
            title: title.into(),
            inventory: Inventory::new(size),
        }
    }

    fn fits(&self) -> bool {
        (MIN_SLOTS..=MAX_SLOTS).contains(&self.inventory.size()) && self.title.len() <= MAX_TITLE_BYTES
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct VirtualContainerOpenRequest {
    pub viewer: Entity,
    pub container: Entity,
}

#[derive(Component)]
pub struct VirtualWindow {
    container: Entity,
    session: u64,
    title: String,
    shown: Inventory,
    reopening: bool,
    refusals: u8,
}

impl VirtualWindow {
    fn new(container: Entity) -> Self {
        Self {
            container,
            session: 0,
            title: String::new(),
            shown: Inventory::new(0),
            reopening: false,
            refusals: 0,
        }
    }

    pub fn container(&self) -> Entity {
        self.container
    }
}

#[derive(Component)]
struct IssuedSessions(u64);

fn next_session(world: &mut World, viewer: Entity) -> u64 {
    let next = world.get::<IssuedSessions>(viewer).map_or(1, |issued| issued.0 + 1);
    world.entity_mut(viewer).insert(IssuedSessions(next));
    next
}

fn close_packet(session_id: u64, kind: VirtualContainerCloseKind, cause: VirtualContainerCloseCause) -> BedrockProtocol {
    BedrockProtocol::VirtualContainerClosePacket(VirtualContainerClosePacket { session_id, kind, cause }.into())
}

fn slot_packet(window: ContainerID, inventory: &Inventory, index: usize) -> BedrockProtocol {
    let stack = inventory.get(index).cloned().unwrap_or_else(ItemStack::air);
    BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: index as u32,
            container_name_data: Some(FullContainerName {
                container: ContainerEnumName::VirtualContainer,
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: stack.to_descriptor((!stack.is_empty()).then(|| inventory.stack_id(index))),
        }
        .into(),
    )
}

fn open_packet(world: &World, window: Entity) -> Option<BedrockProtocol> {
    let (open, state) = (world.get::<Window>(window)?, world.get::<VirtualWindow>(window)?);
    let content = world.get::<VirtualContainer>(state.container)?;
    let slots = (0..content.inventory.size())
        .map(|index| {
            let stack = content.inventory.get(index).cloned().unwrap_or_else(ItemStack::air);
            let mut descriptor = stack.to_actor_descriptor();
            descriptor.net_id = (!stack.is_empty()).then(|| content.inventory.stack_id(index));
            descriptor
        })
        .collect();
    Some(BedrockProtocol::VirtualContainerOpenPacket(
        VirtualContainerOpenPacket {
            window_id: open.id.0 as u8,
            session_id: state.session,
            title: state.title.clone(),
            slots,
        }
        .into(),
    ))
}

pub struct VirtualContainerWindow;

impl WindowBehavior for VirtualContainerWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::VirtualContainer
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        matches!(container, ContainerEnumName::VirtualContainer).then_some(slot)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
        true
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (0..inventory.size()).map(|index| slot_packet(window, inventory, index)).collect()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        let Some(viewer) = world.get::<WindowOf>(window).map(|viewer| viewer.0) else {
            return false;
        };
        let Some(container) = world.get::<VirtualWindow>(window).map(|state| state.container) else {
            return false;
        };
        let Some((title, shown)) = world
            .get::<VirtualContainer>(container)
            .filter(|content| content.fits())
            .map(|content| (content.title.clone(), content.inventory.clone()))
        else {
            return false;
        };
        let session = next_session(world, viewer);
        let Some(mut state) = world.get_mut::<VirtualWindow>(window) else {
            return false;
        };
        state.session = session;
        state.title = title;
        state.shown = shown;
        true
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        world
            .get::<VirtualWindow>(window)
            .and_then(|state| world.get::<VirtualContainer>(state.container))
            .is_some_and(VirtualContainer::fits)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        let state = world.get::<VirtualWindow>(window)?;
        world.get::<VirtualContainer>(state.container).map(|content| content.inventory.clone())
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        let Some(mut state) = world.get_mut::<VirtualWindow>(window) else {
            return;
        };
        let container = state.container;
        state.shown = edited.clone();
        if let Some(mut content) = world.get_mut::<VirtualContainer>(container) {
            content.inventory = edited;
        }
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        let Some(container) = world.get::<VirtualWindow>(window).map(|state| state.container) else {
            return Vec::new();
        };
        let Some(mut windows) = world.try_query::<(Entity, &VirtualWindow)>() else {
            return Vec::new();
        };
        windows
            .iter(world)
            .filter(|(other, state)| *other != window && state.container == container)
            .map(|(other, _)| other)
            .collect()
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        open_packet(world, window).into_iter().collect()
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        world
            .get::<VirtualWindow>(window)
            .map(|state| close_packet(state.session, VirtualContainerCloseKind::Request, VirtualContainerCloseCause::ServerRequested))
            .into_iter()
            .collect()
    }
}

pub fn open_virtual_windows(world: &mut World, mut cursor: Local<MessageCursor<VirtualContainerOpenRequest>>) {
    for request in read_messages(world, &mut cursor) {
        if world.get::<VirtualContainer>(request.container).is_none() {
            continue;
        }
        open_window(world, request.viewer, VIRTUAL_CONTAINER, |window| {
            window.insert(VirtualWindow::new(request.container));
        });
    }
}

fn reopen(world: &mut World, viewer: Entity, window: Entity) {
    let Some(container) = world.get::<VirtualWindow>(window).map(|state| state.container) else {
        return;
    };
    let Some((title, shown)) = world.get::<VirtualContainer>(container).map(|content| (content.title.clone(), content.inventory.clone())) else {
        return;
    };
    let session = next_session(world, viewer);
    if let Some(mut state) = world.get_mut::<VirtualWindow>(window) {
        state.session = session;
        state.title = title;
        state.shown = shown;
        state.reopening = false;
    }
    let packets = open_packet(world, window).into_iter().collect();
    send_packets(world, viewer, packets);
}

fn answer_close(world: &mut World, viewer: Entity, session: u64, cause: VirtualContainerCloseCause) {
    let issued = world.get::<IssuedSessions>(viewer).map_or(0, |issued| issued.0);
    if session == 0 || session > issued {
        return;
    }
    send_packets(world, viewer, vec![close_packet(session, VirtualContainerCloseKind::Confirmed, VirtualContainerCloseCause::Unknown)]);
    let Some(window) = current_window(world, viewer).filter(|window| world.get::<VirtualWindow>(*window).is_some_and(|state| state.session == session) && !world.entity(*window).contains::<Closing>())
    else {
        return;
    };
    let Some(mut state) = world.get_mut::<VirtualWindow>(window) else {
        return;
    };
    let busy = matches!(cause, VirtualContainerCloseCause::UserBusy | VirtualContainerCloseCause::ClientNotReady);
    let retry = !state.reopening && busy && state.refusals < MAX_REFUSALS;
    if retry {
        state.refusals += 1;
    }
    if state.reopening || retry {
        reopen(world, viewer, window);
        return;
    }
    let id = world.get::<Window>(window).map_or(0, |open| open.id.0 as u32);
    close_by_viewer(world, viewer, id);
}

pub fn handle_virtual_closes(world: &mut World, mut cursor: Local<MessageCursor<PacketReceived<VirtualContainerClosePacket>>>) {
    let closes: Vec<(Entity, u64, VirtualContainerCloseCause)> = cursor
        .read(world.resource::<Messages<PacketReceived<VirtualContainerClosePacket>>>())
        .filter(|received| matches!(received.packet.kind, VirtualContainerCloseKind::Closed))
        .map(|received| (received.entity, received.packet.session_id, received.packet.cause.clone()))
        .collect();
    for (viewer, session, cause) in closes {
        answer_close(world, viewer, session, cause);
    }
}

fn sync_virtual_windows(
    containers: Query<&VirtualContainer, Changed<VirtualContainer>>,
    mut windows: Query<(&Window, &WindowOf, &mut VirtualWindow), Without<Closing>>,
    mut sessions: Query<&mut Session>,
) {
    for (open, viewer, mut state) in &mut windows {
        let Ok(content) = containers.get(state.container) else {
            continue;
        };
        let Ok(mut session) = sessions.get_mut(viewer.0) else {
            continue;
        };
        if state.reopening {
            continue;
        }
        if content.title != state.title || content.inventory.size() != state.shown.size() {
            session.send(close_packet(state.session, VirtualContainerCloseKind::Request, VirtualContainerCloseCause::ServerRequested));
            state.reopening = true;
            state.refusals = 0;
            continue;
        }
        let changed: Vec<usize> = (0..content.inventory.size())
            .filter(|index| content.inventory.stack_id(*index) != state.shown.stack_id(*index))
            .collect();
        for index in &changed {
            session.send(slot_packet(open.id, &content.inventory, *index));
        }
        if !changed.is_empty() {
            state.shown = content.inventory.clone();
        }
    }
}

pub struct VirtualContainerPlugin;

impl Plugin for VirtualContainerPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().resource_mut::<WindowBehaviors>().register(VIRTUAL_CONTAINER, Arc::new(VirtualContainerWindow));
        app.route_packet::<VirtualContainerClosePacket>()
            .add_message::<VirtualContainerOpenRequest>()
            .add_systems(
                Players,
                (handle_virtual_closes, open_virtual_windows)
                    .chain()
                    .after(close_invalid_windows)
                    .before(settle_closed_windows)
                    .in_set(WindowStage::Update),
            )
            .add_systems(Players, sync_virtual_windows.after(sync::send_window_opened).in_set(WindowStage::Notify));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_edit::tests::flat_level;
    use crate::inventory::PlayerInventory;
    use crate::inventory::requests::{InventoryOutcome, InventoryRequest, InventoryRequestAttempt, InventoryRequested, InventoryResolved};
    use crate::inventory::stack_request::{Container, SlotAddress, SlotRef, StackAction};
    use crate::inventory::systems::handle_inventory_requests;
    use crate::inventory::window::test_support::{Harness, LargeGridWindow, SPOT};
    use crate::inventory::window::{ContainerChanged, OpenWindows, WindowCloseCause, WindowClosed, close_leaving_windows, despawn_closed_windows, settle_closed_ui};
    use crate::level::DimensionId;
    use crate::world::block_entity::BlockEntityBehaviors;
    use bedrock::protocol::v662::enums::ContainerID;
    use bevy_ecs::message::Messages;
    use bevy_ecs::observer::On;
    use bevy_ecs::prelude::{ResMut, Resource, Schedule};
    use chorus_vanilla_data::window_kind;
    use glam::Vec3;

    #[derive(Debug, PartialEq)]
    enum Sent {
        Open { window: u8, session: u64, title: String, slots: usize },
        Slot { window: u32, slot: u32 },
        Request(u64),
        Confirmed(u64),
        Other,
    }

    struct Fixture {
        harness: Harness,
        requests: Schedule,
        update: Schedule,
        notify: Schedule,
        cleanup: Schedule,
    }

    fn fixture() -> Fixture {
        let mut windows = WindowBehaviors::default();
        windows.register(VIRTUAL_CONTAINER, Arc::new(VirtualContainerWindow));
        windows.register(window_kind::CRAFTING_TABLE, Arc::new(LargeGridWindow));
        let mut harness = Harness::new(
            |blocks| {
                let mut level = flat_level(blocks);
                let table = blocks.get_block_id("minecraft:crafting_table").unwrap();
                assert!(level.dimension_mut(DimensionId(0)).unwrap().set_block(SPOT.into(), 0, table));
                level
            },
            windows,
            BlockEntityBehaviors::default(),
        );
        harness.world.init_resource::<Messages<VirtualContainerOpenRequest>>();
        harness.world.init_resource::<Messages<ContainerChanged>>();
        harness.world.init_resource::<Messages<InventoryRequested>>();
        harness.world.init_resource::<Messages<InventoryResolved>>();
        harness.world.init_resource::<Messages<PacketReceived<VirtualContainerClosePacket>>>();
        harness.world.init_resource::<Messages<crate::network::handler::play::PlayerConnectionChanged>>();
        let mut requests = Schedule::default();
        requests.add_systems(handle_inventory_requests);
        let mut update = Schedule::default();
        update.add_systems(
            (
                close_leaving_windows,
                close_invalid_windows,
                handle_virtual_closes,
                open_virtual_windows,
                settle_closed_windows,
                settle_closed_ui,
            )
                .chain(),
        );
        let mut notify = Schedule::default();
        notify.add_systems((sync::send_window_opened, sync_virtual_windows, sync::send_forced_closes).chain());
        let mut cleanup = Schedule::default();
        cleanup.add_systems(despawn_closed_windows);
        Fixture {
            harness,
            requests,
            update,
            notify,
            cleanup,
        }
    }

    impl Fixture {
        fn viewer(&mut self) -> Entity {
            self.harness.viewer_at(Vec3::new(40.0, 10.0, 40.0))
        }

        fn container(&mut self, title: &str, size: usize) -> Entity {
            self.harness.world.spawn(VirtualContainer::new(title, size)).id()
        }

        fn tick(&mut self) {
            self.requests.run(&mut self.harness.world);
            self.update.run(&mut self.harness.world);
            self.notify.run(&mut self.harness.world);
            self.cleanup.run(&mut self.harness.world);
        }

        fn open(&mut self, viewer: Entity, container: Entity) -> Option<Entity> {
            self.harness.world.write_message(VirtualContainerOpenRequest { viewer, container });
            self.tick();
            self.harness.window_of(viewer)
        }

        fn client_closes(&mut self, viewer: Entity, session_id: u64, cause: VirtualContainerCloseCause) {
            self.harness.world.write_message(PacketReceived {
                entity: viewer,
                sequence: 0,
                packet: VirtualContainerClosePacket {
                    session_id,
                    kind: VirtualContainerCloseKind::Closed,
                    cause,
                },
            });
            self.tick();
        }

        fn sent(&mut self, viewer: Entity) -> Vec<Sent> {
            let mut session = self.harness.world.get_mut::<Session>(viewer).unwrap();
            let sent = session
                .queued()
                .iter()
                .map(|packet| match packet {
                    BedrockProtocol::VirtualContainerOpenPacket(packet) => Sent::Open {
                        window: packet.window_id,
                        session: packet.session_id,
                        title: packet.title.clone(),
                        slots: packet.slots.len(),
                    },
                    BedrockProtocol::InventorySlotPacket(packet) => Sent::Slot {
                        window: packet.container_id,
                        slot: packet.slot,
                    },
                    BedrockProtocol::VirtualContainerClosePacket(packet) => match packet.kind {
                        VirtualContainerCloseKind::Request => Sent::Request(packet.session_id),
                        VirtualContainerCloseKind::Confirmed => Sent::Confirmed(packet.session_id),
                        VirtualContainerCloseKind::Closed => Sent::Other,
                    },
                    _ => Sent::Other,
                })
                .collect();
            session.take_outgoing();
            sent
        }

        fn give(&mut self, viewer: Entity, slot: usize, name: &str, count: u16) {
            let stack = self.harness.stack(name, count);
            self.harness.world.get_mut::<PlayerInventory>(viewer).unwrap().main_mut().set(slot, stack);
        }

        fn main_count(&self, viewer: Entity, slot: usize) -> u16 {
            self.harness.world.get::<PlayerInventory>(viewer).unwrap().main().get(slot).map_or(0, |stack| stack.count)
        }

        fn held(&self, container: Entity, slot: usize) -> u16 {
            self.harness.world.get::<VirtualContainer>(container).unwrap().inventory.get(slot).map_or(0, |stack| stack.count)
        }

        fn request(&mut self, viewer: Entity, actions: Vec<StackAction>) -> InventoryOutcome {
            self.harness.world.write_message(InventoryRequested {
                entity: viewer,
                tag: 1,
                request: InventoryRequest::Stack { request_id: -1, actions },
            });
            self.tick();
            self.harness.world.resource_mut::<Messages<InventoryResolved>>().drain().last().expect("a result").outcome
        }

        fn main_slot(&self, viewer: Entity, slot: usize) -> SlotRef {
            SlotRef {
                address: SlotAddress::new(Container::Main, slot),
                stack_id: self.harness.world.get::<PlayerInventory>(viewer).unwrap().main().stack_id(slot),
            }
        }

        fn container_slot(&self, container: Entity, slot: usize) -> SlotRef {
            SlotRef {
                address: SlotAddress::new(Container::Open, slot),
                stack_id: self.harness.world.get::<VirtualContainer>(container).unwrap().inventory.stack_id(slot),
            }
        }

        fn place(&self, amount: u16, source: SlotRef, destination: SlotRef) -> Vec<StackAction> {
            vec![StackAction::Place { amount, source, destination }]
        }

        fn closed(&self) -> Vec<WindowClosed> {
            self.harness.world.resource::<Messages<WindowClosed>>().iter_current_update_messages().cloned().collect()
        }
    }

    #[test]
    fn opening_sends_the_virtual_open_packet_with_every_slot() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        let stone = fixture.harness.stack("minecraft:stone", 3);
        fixture.harness.world.get_mut::<VirtualContainer>(container).unwrap().inventory.set(4, stone);
        assert!(fixture.open(viewer, container).is_some());
        let sent = fixture.sent(viewer);
        assert_eq!(
            sent[0],
            Sent::Open {
                window: 1,
                session: 1,
                title: "Shop".to_string(),
                slots: 27
            }
        );
        assert!(sent.iter().skip(1).all(|packet| matches!(packet, Sent::Slot { window: 1, .. })));
        let window = fixture.harness.open_window(viewer).unwrap();
        assert_eq!(window.kind, VIRTUAL_CONTAINER);
        assert_eq!(window.id, ContainerID(1));
    }

    #[test]
    fn the_client_accepts_one_to_fifty_four_slots_and_a_title_up_to_two_hundred_fifty_six_bytes() {
        for (size, title, opens) in [
            (MIN_SLOTS, "a".repeat(MAX_TITLE_BYTES), true),
            (MAX_SLOTS, String::new(), true),
            (10, "x".to_string(), true),
            (0, "x".to_string(), false),
            (MAX_SLOTS + 1, "x".to_string(), false),
            (27, "a".repeat(MAX_TITLE_BYTES + 1), false),
        ] {
            let mut fixture = fixture();
            let viewer = fixture.viewer();
            let container = fixture.container(&title, size);
            assert_eq!(fixture.open(viewer, container).is_some(), opens, "size {size} title {}", title.len());
        }
    }

    #[test]
    fn a_player_closing_the_screen_removes_the_window_and_is_confirmed() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        let window = fixture.open(viewer, container).unwrap();
        fixture.sent(viewer);
        fixture.client_closes(viewer, 1, VirtualContainerCloseCause::UserClosed);
        assert_eq!(fixture.sent(viewer), vec![Sent::Confirmed(1)]);
        assert!(fixture.harness.world.get::<OpenWindows>(viewer).is_none());
        assert!(fixture.harness.world.get_entity(window).is_err());
        assert!(fixture.closed().iter().any(|closed| closed.window == window && closed.cause == WindowCloseCause::Player));
        assert!(fixture.harness.world.get_entity(container).is_ok());
    }

    #[test]
    fn a_close_for_a_session_that_was_never_issued_is_ignored() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        fixture.open(viewer, container).unwrap();
        fixture.sent(viewer);
        fixture.client_closes(viewer, 7, VirtualContainerCloseCause::UserClosed);
        assert!(fixture.sent(viewer).is_empty());
        assert!(fixture.harness.window_of(viewer).is_some());
    }

    #[test]
    fn items_move_in_and_out_and_the_other_viewer_sees_every_edit() {
        let mut fixture = fixture();
        let (first, second) = (fixture.viewer(), fixture.viewer());
        let container = fixture.container("Chest", 27);
        fixture.open(first, container).unwrap();
        fixture.open(second, container).unwrap();
        fixture.give(first, 0, "minecraft:stone", 3);
        fixture.sent(first);
        fixture.sent(second);

        let moved_in = fixture.place(2, fixture.main_slot(first, 0), fixture.container_slot(container, 3));
        assert!(matches!(fixture.request(first, moved_in), InventoryOutcome::Applied(_)));
        assert_eq!((fixture.main_count(first, 0), fixture.held(container, 3)), (1, 2));
        assert_eq!(fixture.sent(second), vec![Sent::Slot { window: 1, slot: 3 }]);
        assert!(fixture.sent(first).is_empty());

        let moved_out = fixture.place(2, fixture.container_slot(container, 3), fixture.main_slot(first, 5));
        assert!(matches!(fixture.request(first, moved_out), InventoryOutcome::Applied(_)));
        assert_eq!((fixture.main_count(first, 5), fixture.held(container, 3)), (2, 0));
        assert_eq!(fixture.sent(second), vec![Sent::Slot { window: 1, slot: 3 }]);
    }

    #[test]
    fn game_edits_to_the_container_reach_every_viewer_once() {
        let mut fixture = fixture();
        let (first, second) = (fixture.viewer(), fixture.viewer());
        let container = fixture.container("Chest", 27);
        fixture.open(first, container).unwrap();
        fixture.open(second, container).unwrap();
        fixture.sent(first);
        fixture.sent(second);
        let stone = fixture.harness.stack("minecraft:stone", 1);
        fixture.harness.world.get_mut::<VirtualContainer>(container).unwrap().inventory.set(8, stone);
        fixture.tick();
        assert_eq!(fixture.sent(first), vec![Sent::Slot { window: 1, slot: 8 }]);
        assert_eq!(fixture.sent(second), vec![Sent::Slot { window: 1, slot: 8 }]);
        fixture.tick();
        assert!(fixture.sent(first).is_empty());
    }

    #[test]
    fn container_changes_name_the_viewer_the_window_and_the_slots() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Chest", 27);
        let window = fixture.open(viewer, container).unwrap();
        fixture.give(viewer, 0, "minecraft:stone", 1);
        let actions = fixture.place(1, fixture.main_slot(viewer, 0), fixture.container_slot(container, 6));
        fixture.request(viewer, actions);
        let changes: Vec<_> = fixture
            .harness
            .world
            .resource::<Messages<ContainerChanged>>()
            .iter_current_update_messages()
            .map(|change| (change.viewer, change.window, change.slots.clone()))
            .collect();
        assert_eq!(changes, vec![(viewer, window, vec![6])]);
    }

    #[test]
    fn a_cancelled_attempt_rejects_the_request_and_leaves_both_inventories_alone() {
        let mut fixture = fixture();
        fixture.harness.world.add_observer(|mut attempt: On<InventoryRequestAttempt>| {
            if attempt.touches_window() {
                attempt.cancel();
            }
        });
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        fixture.open(viewer, container).unwrap();
        fixture.give(viewer, 0, "minecraft:stone", 3);
        let into_container = fixture.place(1, fixture.main_slot(viewer, 0), fixture.container_slot(container, 3));
        assert!(matches!(fixture.request(viewer, into_container), InventoryOutcome::Rejected));
        assert_eq!((fixture.main_count(viewer, 0), fixture.held(container, 3)), (3, 0));
        let within_inventory = fixture.place(1, fixture.main_slot(viewer, 0), fixture.main_slot(viewer, 1));
        assert!(matches!(fixture.request(viewer, within_inventory), InventoryOutcome::Applied(_)));
        assert_eq!((fixture.main_count(viewer, 0), fixture.main_count(viewer, 1)), (2, 1));
    }

    #[derive(Resource, Default)]
    struct Attempts(Vec<(Entity, Option<Entity>, Vec<usize>, bool)>);

    #[test]
    fn every_request_is_announced_with_the_containers_it_touches() {
        let mut fixture = fixture();
        fixture.harness.world.init_resource::<Attempts>();
        fixture.harness.world.add_observer(|attempt: On<InventoryRequestAttempt>, mut seen: ResMut<Attempts>| {
            seen.0.push((attempt.viewer, attempt.window, attempt.window_slots(), attempt.touches_window()));
        });
        let viewer = fixture.viewer();
        let container = fixture.container("Chest", 27);
        fixture.give(viewer, 0, "minecraft:stone", 3);
        let plain = fixture.place(1, fixture.main_slot(viewer, 0), fixture.main_slot(viewer, 1));
        fixture.request(viewer, plain);
        let window = fixture.open(viewer, container).unwrap();
        let into_container = fixture.place(1, fixture.main_slot(viewer, 0), fixture.container_slot(container, 5));
        fixture.request(viewer, into_container);
        assert_eq!(
            fixture.harness.world.resource::<Attempts>().0,
            vec![(viewer, None, vec![], false), (viewer, Some(window), vec![5], true)]
        );
    }

    #[test]
    fn despawning_the_container_closes_it_for_everyone() {
        let mut fixture = fixture();
        let (first, second) = (fixture.viewer(), fixture.viewer());
        let container = fixture.container("Chest", 27);
        let (a, b) = (fixture.open(first, container).unwrap(), fixture.open(second, container).unwrap());
        fixture.sent(first);
        fixture.sent(second);
        fixture.harness.world.despawn(container);
        fixture.tick();
        for (viewer, window) in [(first, a), (second, b)] {
            assert_eq!(fixture.sent(viewer), vec![Sent::Request(1)]);
            assert!(fixture.harness.world.get_entity(window).is_err());
            assert!(fixture.harness.world.get::<OpenWindows>(viewer).is_none());
        }
        assert!(fixture.closed().iter().all(|closed| closed.cause == WindowCloseCause::Unreachable));
        fixture.client_closes(first, 1, VirtualContainerCloseCause::ServerRequested);
        assert_eq!(fixture.sent(first), vec![Sent::Confirmed(1)]);
    }

    #[test]
    fn changing_the_title_reopens_the_container_for_every_viewer() {
        let mut fixture = fixture();
        let (first, second) = (fixture.viewer(), fixture.viewer());
        let container = fixture.container("Before", 27);
        fixture.open(first, container).unwrap();
        fixture.open(second, container).unwrap();
        fixture.sent(first);
        fixture.sent(second);
        fixture.harness.world.get_mut::<VirtualContainer>(container).unwrap().title = "After".to_string();
        fixture.tick();
        assert_eq!(fixture.sent(first), vec![Sent::Request(1)]);
        assert_eq!(fixture.sent(second), vec![Sent::Request(1)]);
        fixture.client_closes(first, 1, VirtualContainerCloseCause::ServerRequested);
        fixture.client_closes(second, 1, VirtualContainerCloseCause::ServerRequested);
        let reopened = |session, title: &str| Sent::Open {
            window: 1,
            session,
            title: title.to_string(),
            slots: 27,
        };
        assert_eq!(fixture.sent(first), vec![Sent::Confirmed(1), reopened(2, "After")]);
        assert_eq!(fixture.sent(second), vec![Sent::Confirmed(1), reopened(2, "After")]);
        assert!(fixture.harness.window_of(first).is_some());
        assert!(fixture.harness.window_of(second).is_some());
    }

    #[test]
    fn resizing_the_container_reopens_it_because_the_capacity_is_fixed() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Chest", 27);
        fixture.open(viewer, container).unwrap();
        fixture.sent(viewer);
        fixture.harness.world.get_mut::<VirtualContainer>(container).unwrap().inventory = Inventory::new(54);
        fixture.tick();
        assert_eq!(fixture.sent(viewer), vec![Sent::Request(1)]);
        fixture.client_closes(viewer, 1, VirtualContainerCloseCause::ServerRequested);
        assert_eq!(
            fixture.sent(viewer),
            vec![
                Sent::Confirmed(1),
                Sent::Open {
                    window: 1,
                    session: 2,
                    title: "Chest".to_string(),
                    slots: 54
                }
            ]
        );
    }

    #[test]
    fn a_busy_client_gets_the_container_again_up_to_twenty_times() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        let window = fixture.open(viewer, container).unwrap();
        fixture.sent(viewer);
        for attempt in 1..=u64::from(MAX_REFUSALS) {
            fixture.client_closes(viewer, attempt, VirtualContainerCloseCause::UserBusy);
            let sent = fixture.sent(viewer);
            assert_eq!(sent.len(), 2, "attempt {attempt}");
            assert_eq!(sent[0], Sent::Confirmed(attempt));
            assert!(matches!(sent[1], Sent::Open { session, .. } if session == attempt + 1));
        }
        let last = u64::from(MAX_REFUSALS) + 1;
        fixture.client_closes(viewer, last, VirtualContainerCloseCause::ClientNotReady);
        assert_eq!(fixture.sent(viewer), vec![Sent::Confirmed(last)]);
        assert!(fixture.harness.world.get_entity(window).is_err());
        assert!(fixture.closed().iter().any(|closed| closed.cause == WindowCloseCause::Player));
    }

    #[test]
    fn a_player_who_closed_while_a_title_change_was_pending_still_gets_the_reopen() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Before", 27);
        fixture.open(viewer, container).unwrap();
        fixture.harness.world.get_mut::<VirtualContainer>(container).unwrap().title = "After".to_string();
        fixture.tick();
        fixture.sent(viewer);
        fixture.client_closes(viewer, 1, VirtualContainerCloseCause::UserClosed);
        assert!(matches!(fixture.sent(viewer)[..], [Sent::Confirmed(1), Sent::Open { session: 2, .. }]));
    }

    #[test]
    fn session_ids_only_increase_across_windows() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        fixture.open(viewer, container).unwrap();
        fixture.client_closes(viewer, 1, VirtualContainerCloseCause::UserClosed);
        fixture.sent(viewer);
        fixture.open(viewer, container).unwrap();
        assert!(matches!(fixture.sent(viewer)[0], Sent::Open { session: 2, window: 2, .. }));
    }

    #[test]
    fn a_viewer_has_one_window_at_a_time_across_block_and_virtual_windows() {
        let mut fixture = fixture();
        let viewer = fixture.harness.viewer_near(SPOT);
        let container = fixture.container("Shop", 27);
        fixture.harness.request_open(viewer, SPOT);
        fixture.harness.update();
        let table = fixture.harness.window_of(viewer).unwrap();
        assert!(fixture.open(viewer, container).is_some_and(|window| window == table));
        assert_eq!(fixture.harness.open_window(viewer).unwrap().kind, window_kind::CRAFTING_TABLE);

        let other = fixture.viewer();
        let window = fixture.open(other, container).unwrap();
        fixture.harness.request_open(other, SPOT);
        fixture.harness.update();
        assert_eq!(fixture.harness.window_of(other), Some(window));
        assert_eq!(fixture.harness.open_window(other).unwrap().kind, VIRTUAL_CONTAINER);
    }

    #[test]
    fn a_disconnecting_viewer_takes_the_window_along() {
        let mut fixture = fixture();
        let viewer = fixture.viewer();
        let container = fixture.container("Shop", 27);
        let window = fixture.open(viewer, container).unwrap();
        fixture
            .harness
            .world
            .write_message(crate::network::handler::play::PlayerConnectionChanged::Quit { entity: viewer, name: String::new() });
        fixture.tick();
        assert!(fixture.harness.world.get_entity(window).is_err());
        assert!(fixture.closed().iter().any(|closed| closed.cause == WindowCloseCause::Disconnected));
    }
}
