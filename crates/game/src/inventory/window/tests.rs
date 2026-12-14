use super::test_support::{Harness, LargeGridWindow, SPOT};
use super::*;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block_edit::tests::flat_level;
use crate::entity::components::transform::Transform;
use crate::inventory::block_window::{BlockWindow, WatchedWindow, pin_open_windows, relay_refreshes};
use crate::inventory::{UI_CRAFTING, UI_LARGE_GRID};
use crate::registry::block_registry::BlockRegistry;
use crate::world::block_entity::ActiveBlockEntities;
use crate::world::block_entity::{Activation, BlockEntityBehavior, BlockEntityBehaviors, BlockEntityChanges, BlockEntityContext, BlockEntityOutcome, BlockEntityState, BlockEntityUpdated};
use bedrock::protocol::v662::packets::ContainerSetDataPacket;
use bevy_ecs::system::RunSystemOnce;
use chorus_vanilla_data::window_kind;
use glam::{IVec3, Vec3};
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

    fn data_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        world.get::<Window>(window).map(|open| marker(open.id, DATA_MARK)).into_iter().collect()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        block_window::open_stored(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::stored_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_stored(world, window, edited);
    }

    fn effects(&self, world: &World, window: Entity, open: bool) -> Vec<WindowEffect> {
        let Some(BlockWindow(at)) = world.get::<BlockWindow>(window) else {
            return Vec::new();
        };
        vec![WindowEffect::BlockEvent {
            at: *at,
            event: 1,
            value: i32::from(open),
        }]
    }

    fn co_viewers(&self, world: &World, window: Entity) -> Vec<Entity> {
        block_window::co_viewers(world, window)
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

fn dummy(register_window: bool) -> Harness {
    let mut windows = WindowBehaviors::default();
    if register_window {
        windows.register(window_kind::FURNACE, Arc::new(DummyWindow));
    }
    let mut behaviors = BlockEntityBehaviors::default();
    behaviors.register("Furnace", Arc::new(DummyEntity));
    Harness::new(
        |blocks| {
            let mut level = flat_level(blocks);
            let furnace = blocks.get_block_id("minecraft:furnace").unwrap();
            assert!(level.dimension_mut(DimensionId(0)).unwrap().set_block(SPOT.into(), 0, furnace));
            level
        },
        windows,
        behaviors,
    )
}

fn spot_key() -> BlockEntityKey {
    BlockEntityKey::new(DimensionId(0), SPOT)
}

fn far() -> Vec3 {
    SPOT.as_vec3() + Vec3::new(50.0, 0.0, 0.0)
}

#[test]
fn opening_resolves_the_block_entity_and_pins_it() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).expect("opens");

    assert_eq!(
        harness.world.get::<Window>(window),
        Some(&Window {
            kind: window_kind::FURNACE,
            id: ContainerID(1)
        })
    );
    assert_eq!(harness.world.get::<WindowOf>(window), Some(&WindowOf(viewer)));
    assert_eq!(harness.world.get::<BlockWindow>(window), Some(&BlockWindow(spot_key())));
    let store = harness.world.resource::<ActiveBlockEntities>();
    assert!(store.contains(&spot_key()));
    assert!(store.is_pinned(&spot_key()));
    assert_eq!(harness.world.resource::<Messages<WindowOpened>>().len(), 1);
}

#[test]
fn opening_is_refused_when_out_of_reach_without_a_window_component_or_without_a_behavior() {
    let mut harness = dummy(true);
    let distant = harness.viewer_at(far());
    assert!(harness.open(distant, SPOT).is_none());
    assert!(harness.world.resource::<ActiveBlockEntities>().is_empty());

    let stone = IVec3::new(6, 10, 6);
    let id = harness.world.resource::<BlockRegistry>().get_block_id("minecraft:stone").unwrap();
    assert!(harness.world.resource_mut::<Level>().dimension_mut(DimensionId(0)).unwrap().set_block(stone.into(), 0, id));
    let viewer = harness.viewer_near(stone);
    assert!(harness.open(viewer, stone).is_none());
    assert!(harness.world.resource::<ActiveBlockEntities>().is_empty());

    let mut unregistered = dummy(false);
    let viewer = unregistered.viewer_near(SPOT);
    assert!(unregistered.open(viewer, SPOT).is_none());
    assert!(!unregistered.world.resource::<ActiveBlockEntities>().is_pinned(&spot_key()));
}

#[test]
fn a_vetoed_window_is_not_opened_and_the_reason_is_sent() {
    let mut harness = dummy(true);
    harness.world.add_observer(|mut attempt: bevy_ecs::observer::On<WindowOpenAttempt>| attempt.cancel_with("closed"));
    let viewer = harness.viewer_near(SPOT);
    assert!(harness.open(viewer, SPOT).is_none());
    assert!(harness.world.resource::<Messages<WindowOpened>>().is_empty());
    let texts: Vec<_> = harness
        .world
        .resource::<Messages<PlayerTextRequest>>()
        .iter_current_update_messages()
        .map(|message| message.text.clone())
        .collect();
    assert_eq!(texts, vec!["closed".to_string()]);
    assert!(harness.world.get::<OpenWindows>(viewer).is_none());
}

#[test]
fn the_attempt_names_the_viewer_the_kind_and_the_window() {
    let mut harness = dummy(true);
    harness
        .world
        .add_observer(|attempt: bevy_ecs::observer::On<WindowOpenAttempt>, mut seen: ResMut<Seen>| seen.0.push((attempt.viewer, attempt.kind.clone(), attempt.window)));
    harness.world.init_resource::<Seen>();
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    assert_eq!(harness.world.resource::<Seen>().0, vec![(viewer, window_kind::FURNACE, window)]);
}

#[derive(Resource, Default)]
struct Seen(Vec<(Entity, WindowKind, Entity)>);

#[test]
fn closing_removes_the_pin_on_the_next_pin_pass() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    harness.world.run_system_once(pin_open_windows).unwrap();
    assert!(harness.world.resource::<ActiveBlockEntities>().is_pinned(&spot_key()));

    let id = harness.world.get::<Window>(window).unwrap().id;
    harness.world.write_message(WindowCloseRequest { entity: viewer, window: id.0 as u32 });
    harness.tick();
    assert!(harness.world.get_entity(window).is_err());
    harness.world.run_system_once(pin_open_windows).unwrap();
    assert!(!harness.world.resource::<ActiveBlockEntities>().is_pinned(&spot_key()));
}

#[test]
fn a_disconnecting_viewer_takes_its_window_along_without_leaking_pins() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    harness.world.run_system_once(pin_open_windows).unwrap();

    harness.world.write_message(PlayerConnectionChanged::Quit { entity: viewer, name: "Steve".into() });
    harness.update();
    assert_eq!(harness.closed().iter().map(|closed| closed.cause).collect::<Vec<_>>(), vec![WindowCloseCause::Disconnected]);

    harness.world.despawn(viewer);
    assert!(harness.world.get_entity(window).is_err());
    harness.world.run_system_once(pin_open_windows).unwrap();
    assert!(!harness.world.resource::<ActiveBlockEntities>().is_pinned(&spot_key()));
}

#[test]
fn a_viewer_has_one_window_at_a_time_even_while_it_is_closing() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    let first = harness.open(viewer, SPOT).unwrap();
    harness.request_open(viewer, SPOT);
    harness.update();
    assert_eq!(harness.window_of(viewer), Some(first));
    assert_eq!(harness.world.resource::<Messages<WindowOpened>>().len(), 1);

    let id = harness.world.get::<Window>(first).unwrap().id;
    harness.world.write_message(WindowCloseRequest { entity: viewer, window: id.0 as u32 });
    harness.request_open(viewer, SPOT);
    harness.requests();
    harness.update();
    assert_eq!(harness.window_of(viewer), Some(first));
    assert_eq!(harness.world.resource::<Messages<WindowOpened>>().len(), 1);

    harness.cleanup();
    assert_eq!(harness.window_of(viewer), None);
    let second = harness.open(viewer, SPOT).unwrap();
    assert_eq!(harness.world.get::<Window>(second).unwrap().id, ContainerID(2));
}

#[test]
fn window_ids_count_up_from_one_and_wrap_after_ninety_nine() {
    let mut world = World::new();
    let viewer = world.spawn_empty().id();
    assert_eq!(allocate_id(&mut world, viewer), ContainerID(1));
    assert_eq!(allocate_id(&mut world, viewer), ContainerID(2));
    world.entity_mut(viewer).insert(WindowCounter(98));
    assert_eq!(allocate_id(&mut world, viewer), ContainerID(99));
    assert_eq!(allocate_id(&mut world, viewer), ContainerID(1));
}

fn closes_with(harness: &mut Harness, viewer: Entity, cause: WindowCloseCause) {
    harness.update();
    let closed = harness.closed();
    assert_eq!(closed.len(), 1, "{cause:?}");
    assert_eq!((closed[0].viewer, closed[0].cause), (viewer, cause));
    assert!(harness.world.get::<Closing>(closed[0].window).is_some());
    harness.cleanup();
    assert!(harness.window_of(viewer).is_none());
}

#[test]
fn a_window_closes_when_the_viewer_walks_away() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    harness.world.get_mut::<Transform>(viewer).unwrap().position = far();
    closes_with(&mut harness, viewer, WindowCloseCause::Unreachable);
}

#[test]
fn a_window_closes_when_the_viewer_dies() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    harness.world.entity_mut(viewer).insert(Dead);
    closes_with(&mut harness, viewer, WindowCloseCause::Dead);
}

#[test]
fn a_window_closes_when_the_viewer_changes_dimension() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    harness.world.get_mut::<ChunkView>(viewer).unwrap().dimension = DimensionId(1);
    closes_with(&mut harness, viewer, WindowCloseCause::DimensionChanged);
}

#[test]
fn a_window_closes_when_its_block_is_gone() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    let air = harness.world.resource::<BlockRegistry>().air();
    assert!(harness.world.resource_mut::<Level>().dimension_mut(DimensionId(0)).unwrap().set_block(SPOT.into(), 0, air));
    closes_with(&mut harness, viewer, WindowCloseCause::Unreachable);
}

#[test]
fn a_window_closes_when_the_viewer_can_no_longer_interact() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    *harness.world.get_mut::<Gamemode>(viewer).unwrap() = Gamemode::Spectator;
    closes_with(&mut harness, viewer, WindowCloseCause::Unreachable);
}

fn refreshed(refreshes: &[WindowRefreshRequest], viewer: Entity) -> Option<(bool, bool)> {
    refreshes.iter().find(|refresh| refresh.viewer == viewer).map(|refresh| (refresh.slots, refresh.progress))
}

fn watching(window: Entity, viewer: Entity, keys: &[BlockEntityKey]) -> WatchedWindow {
    WatchedWindow { window, viewer, keys: keys.to_vec() }
}

#[test]
fn updates_are_relayed_once_to_each_viewer_of_the_block_entity_only() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    let (first, second, other) = (harness.world.spawn_empty().id(), harness.world.spawn_empty().id(), harness.world.spawn_empty().id());
    let elsewhere = BlockEntityKey::new(DimensionId(0), IVec3::new(9, 9, 9));
    let watched = [
        watching(harness.world.spawn_empty().id(), first, &[spot_key()]),
        watching(harness.world.spawn_empty().id(), second, &[spot_key()]),
        watching(harness.world.spawn_empty().id(), other, &[elsewhere]),
    ];
    let update = BlockEntityUpdated {
        key: spot_key(),
        changed: BlockEntityChanges { items: true, progress: true },
        editors: Vec::new(),
        sounds: Vec::new(),
    };

    let refreshes = relay_refreshes(&[update], harness.world.resource::<ActiveBlockEntities>(), &watched);
    assert_eq!(refreshed(&refreshes, first), Some((true, true)));
    assert_eq!(refreshed(&refreshes, second), Some((true, true)));
    assert_eq!(refreshed(&refreshes, other), None);
    assert_eq!(refreshes.len(), 2);
}

#[test]
fn a_viewer_who_made_the_edit_only_gets_the_changes_it_did_not_cause() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    let (editor, watcher) = (harness.world.spawn_empty().id(), harness.world.spawn_empty().id());
    let watched = [
        watching(harness.world.spawn_empty().id(), editor, &[spot_key()]),
        watching(harness.world.spawn_empty().id(), watcher, &[spot_key()]),
    ];
    let update = BlockEntityUpdated {
        key: spot_key(),
        changed: BlockEntityChanges::default(),
        editors: vec![editor],
        sounds: Vec::new(),
    };

    let refreshes = relay_refreshes(&[update], harness.world.resource::<ActiveBlockEntities>(), &watched);
    assert_eq!(refreshed(&refreshes, editor), None);
    assert_eq!(refreshed(&refreshes, watcher), Some((true, false)));
}

#[test]
fn a_paired_window_is_refreshed_by_either_of_its_blocks() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    let follower = BlockEntityKey::new(DimensionId(0), IVec3::new(5, 10, 4));
    let reader = harness.world.spawn_empty().id();
    let watched = [watching(harness.world.spawn_empty().id(), reader, &[spot_key(), follower])];
    let update = BlockEntityUpdated {
        key: spot_key(),
        changed: BlockEntityChanges { items: true, progress: false },
        editors: Vec::new(),
        sounds: Vec::new(),
    };
    let refreshes = relay_refreshes(&[update], harness.world.resource::<ActiveBlockEntities>(), &watched);
    assert_eq!(refreshed(&refreshes, reader), Some((true, false)));
}

#[test]
fn opening_and_closing_run_the_effects_once_per_settled_window() {
    let mut harness = dummy(true);
    let first = harness.viewer_near(SPOT);
    let second = harness.viewer_near(SPOT);
    harness.open(first, SPOT).unwrap();
    assert_eq!(harness.events(), vec![(SPOT, 1)]);
    harness.open(second, SPOT).unwrap();
    assert_eq!(harness.events(), vec![(SPOT, 1)]);

    let id = |harness: &Harness, viewer| harness.open_window(viewer).unwrap().id.0 as u32;
    harness.world.write_message(WindowCloseRequest {
        entity: first,
        window: id(&harness, first),
    });
    harness.tick();
    assert_eq!(harness.events(), vec![(SPOT, 1)]);

    harness.world.write_message(WindowCloseRequest {
        entity: second,
        window: id(&harness, second),
    });
    harness.tick();
    assert_eq!(harness.events(), vec![(SPOT, 1), (SPOT, 0)]);
}

#[test]
fn two_windows_closing_together_lower_the_lid_once() {
    let mut harness = dummy(true);
    let first = harness.viewer_near(SPOT);
    let second = harness.viewer_near(SPOT);
    harness.open(first, SPOT).unwrap();
    harness.open(second, SPOT).unwrap();
    for viewer in [first, second] {
        let id = harness.open_window(viewer).unwrap().id.0 as u32;
        harness.world.write_message(WindowCloseRequest { entity: viewer, window: id });
    }
    harness.tick();
    assert_eq!(harness.events(), vec![(SPOT, 1), (SPOT, 0)]);
}

#[test]
fn a_new_window_opened_after_the_last_one_closed_raises_the_lid_again() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    let id = harness.open_window(viewer).unwrap().id.0 as u32;
    harness.world.write_message(WindowCloseRequest { entity: viewer, window: id });
    harness.tick();
    harness.open(viewer, SPOT).unwrap();
    assert_eq!(harness.events(), vec![(SPOT, 1), (SPOT, 0), (SPOT, 1)]);
}

#[test]
fn opening_sends_the_open_slot_and_data_packets_and_closing_by_force_sends_the_close() {
    let mut harness = dummy(true);
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    let mut schedule = bevy_ecs::schedule::Schedule::default();
    schedule.add_systems((sync::send_window_opened, sync::send_forced_closes).chain());
    schedule.run(&mut harness.world);
    let mut session = harness.world.get_mut::<Session>(viewer).unwrap();
    let kinds: Vec<&str> = session
        .queued()
        .iter()
        .map(|packet| match packet {
            BedrockProtocol::ContainerOpenPacket(_) => "open",
            BedrockProtocol::ContainerSetDataPacket(packet) if packet.id == SLOT_MARK => "slots",
            BedrockProtocol::ContainerSetDataPacket(packet) if packet.id == DATA_MARK => "data",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, vec!["open", "slots", "data"]);
    session.take_outgoing();

    harness.world.get_mut::<Transform>(viewer).unwrap().position = far();
    harness.update();
    schedule.run(&mut harness.world);
    let session = harness.world.get::<Session>(viewer).unwrap();
    assert!(matches!(session.queued(), [BedrockProtocol::ContainerClosePacket(packet)] if packet.server_initiated_close));
    assert!(harness.world.get::<Closing>(window).is_some());
}

const SECOND_TABLE: IVec3 = IVec3::new(6, 10, 4);

fn table() -> Harness {
    let mut windows = WindowBehaviors::default();
    windows.register(window_kind::CRAFTING_TABLE, Arc::new(LargeGridWindow));
    Harness::new(
        |blocks| {
            let mut level = flat_level(blocks);
            let table = blocks.get_block_id("minecraft:crafting_table").unwrap();
            for at in [SPOT, SECOND_TABLE] {
                assert!(level.dimension_mut(DimensionId(0)).unwrap().set_block(at.into(), 0, table));
            }
            level
        },
        windows,
        BlockEntityBehaviors::default(),
    )
}

fn grid_stone(harness: &mut Harness, viewer: Entity) {
    let stone = harness.stack("minecraft:stone", 3);
    harness.world.get_mut::<PlayerInventory>(viewer).unwrap().ui_mut().set(UI_LARGE_GRID.start + 4, stone);
}

fn grid_returned(harness: &Harness, viewer: Entity) -> bool {
    let inventory = harness.world.get::<PlayerInventory>(viewer).unwrap();
    inventory.ui().slots()[UI_CRAFTING].iter().all(ItemStack::is_empty) && inventory.main().slots().iter().any(|stack| stack.count == 3)
}

#[test]
fn a_crafting_table_opens_as_a_window_with_the_large_grid() {
    let mut harness = table();
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    assert_eq!(harness.world.get::<Window>(window).unwrap().kind, window_kind::CRAFTING_TABLE);
    assert_eq!(harness.world.get::<BlockWindow>(window), Some(&BlockWindow(spot_key())));
    let behavior = window_behavior(&harness.world, window).unwrap();
    assert!(behavior.large_grid());
    assert_eq!(behavior.ui_slots(), [UI_LARGE_GRID]);
    assert!(matches!(
        &behavior.open_packets(&harness.world, window)[..],
        [BedrockProtocol::ContainerOpenPacket(packet)] if matches!(packet.container_type, ContainerType::Workbench) && packet.position.x == SPOT.x && packet.position.z == SPOT.z
    ));
}

#[test]
fn closing_a_crafting_table_returns_the_grid_and_reports_the_change() {
    let mut harness = table();
    let viewer = harness.viewer_near(SPOT);
    let window = harness.open(viewer, SPOT).unwrap();
    grid_stone(&mut harness, viewer);
    let id = harness.world.get::<Window>(window).unwrap().id;
    harness.world.write_message(WindowCloseRequest { entity: viewer, window: id.0 as u32 });
    harness.tick();
    assert!(harness.window_of(viewer).is_none());
    assert!(grid_returned(&harness, viewer));
    let grid = harness.world.resource::<Messages<CraftingGridChanged>>();
    assert!(grid.iter_current_update_messages().all(|message| message.entity == viewer) && grid.len() == 1);
}

#[test]
fn walking_away_from_a_crafting_table_closes_it_and_returns_the_grid() {
    let mut harness = table();
    let viewer = harness.viewer_near(SPOT);
    harness.open(viewer, SPOT).unwrap();
    grid_stone(&mut harness, viewer);
    harness.world.get_mut::<Transform>(viewer).unwrap().position = far();
    closes_with(&mut harness, viewer, WindowCloseCause::Unreachable);
    assert!(grid_returned(&harness, viewer));
}

#[test]
fn a_crafting_table_cannot_be_opened_while_another_window_is_open() {
    let mut harness = table();
    let viewer = harness.viewer_near(SPOT);
    let first = harness.open(viewer, SPOT).unwrap();
    harness.request_open(viewer, SECOND_TABLE);
    harness.update();
    assert_eq!(harness.window_of(viewer), Some(first));
    assert_eq!(harness.world.resource::<Messages<WindowOpened>>().len(), 1);
}

struct UiWindow;

impl WindowBehavior for UiWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Enchantment
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn ui_slots(&self) -> &'static [Range<usize>] {
        const INPUTS: Range<usize> = 14..16;
        std::slice::from_ref(&INPUTS)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
        true
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn open(&self, _world: &mut World, _window: Entity) -> bool {
        true
    }

    fn is_valid(&self, _world: &World, _window: Entity) -> bool {
        true
    }

    fn inventory(&self, _world: &World, _window: Entity) -> Option<Inventory> {
        None
    }

    fn commit(&self, _world: &mut World, _window: Entity, _edited: Inventory) {}

    fn open_packets(&self, _world: &World, _window: Entity) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn close_packets(&self, _world: &World, _window: Entity) -> Vec<BedrockProtocol> {
        Vec::new()
    }
}

fn close_message(player: Entity) -> WindowClosed {
    WindowClosed {
        viewer: player,
        window: Entity::PLACEHOLDER,
        kind: window_kind::ENCHANTING_TABLE,
        id: ContainerID(7),
        cause: WindowCloseCause::Player,
    }
}

fn ui_world(full: bool, grid_item: bool) -> (World, Entity) {
    let mut world = World::new();
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    world.init_resource::<Messages<WindowClosed>>();
    world.init_resource::<Messages<InventoryActivity>>();
    world.init_resource::<Messages<CraftingGridChanged>>();
    let mut windows = WindowBehaviors::default();
    windows.register(window_kind::ENCHANTING_TABLE, Arc::new(UiWindow));
    world.insert_resource(windows);
    let stone = world.resource::<ItemRegistry>().get("minecraft:stone").expect("stone exists");
    let stack = |count| ItemStack {
        id: stone,
        count,
        ..ItemStack::default()
    };
    let mut inventory = PlayerInventory::default();
    inventory.ui_mut().set(14, stack(2));
    if grid_item {
        inventory.ui_mut().set(UI_CRAFTING.start, stack(3));
    }
    for slot in (0..crate::inventory::MAIN_SIZE).filter(|_| full) {
        inventory.main_mut().set(slot, stack(64));
    }
    let player = world.spawn(inventory).id();
    world.write_message(close_message(player));
    world.run_system_once(settle_closed_ui).expect("system runs");
    (world, player)
}

fn main_counts(world: &World, player: Entity) -> Vec<u16> {
    world
        .get::<PlayerInventory>(player)
        .unwrap()
        .main()
        .slots()
        .iter()
        .filter(|stack| !stack.is_empty())
        .map(|stack| stack.count)
        .collect()
}

#[test]
fn closing_a_window_returns_its_ui_slots_to_the_inventory() {
    let (world, player) = ui_world(false, false);
    assert!(world.get::<PlayerInventory>(player).unwrap().ui().slots().iter().all(ItemStack::is_empty));
    assert_eq!(main_counts(&world, player), vec![2]);
    assert!(world.resource::<Messages<CraftingGridChanged>>().is_empty());
    assert!(world.resource::<Messages<InventoryActivity>>().is_empty());
}

#[test]
fn closing_a_window_returns_the_crafting_grid_with_its_ui_slots() {
    let (world, player) = ui_world(false, true);
    assert!(world.get::<PlayerInventory>(player).unwrap().ui().slots().iter().all(ItemStack::is_empty));
    let mut returned = main_counts(&world, player);
    returned.sort();
    assert_eq!(returned, vec![5]);
    assert_eq!(world.resource::<Messages<CraftingGridChanged>>().len(), 1);
}

#[test]
fn ui_items_that_do_not_fit_are_dropped() {
    let (world, player) = ui_world(true, false);
    assert!(world.get::<PlayerInventory>(player).unwrap().ui().slots().iter().all(ItemStack::is_empty));
    let dropped = world
        .resource::<Messages<InventoryActivity>>()
        .iter_current_update_messages()
        .filter(|message| matches!(message, InventoryActivity::Dropped { stack, .. } if stack.count == 2))
        .count();
    assert_eq!(dropped, 1);
}

#[test]
fn the_cursor_stays_where_it_is_when_a_window_closes() {
    use crate::inventory::UI_CURSOR;
    let (mut world, player) = ui_world(false, false);
    let stone = world.resource::<ItemRegistry>().get("minecraft:stone").expect("stone exists");
    world.get_mut::<PlayerInventory>(player).unwrap().ui_mut().set(
        UI_CURSOR,
        ItemStack {
            id: stone,
            count: 1,
            ..ItemStack::default()
        },
    );
    world.write_message(close_message(player));
    world.run_system_once(settle_closed_ui).expect("system runs");
    assert_eq!(world.get::<PlayerInventory>(player).unwrap().ui().get(UI_CURSOR).map(|stack| stack.count), Some(1));
}
