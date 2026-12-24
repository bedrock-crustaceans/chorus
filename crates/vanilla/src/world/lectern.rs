use crate::actor::item::spawn_item;
use crate::block::component::lectern_component::LecternComponent;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::{BlockAction, BlockActionRequest, consume_held_item};
use crate::entity::components::transform::Transform;
use crate::inventory::block_window::{BlockWindow, BlockWindowRequest, is_valid, within_reach};
use crate::inventory::container::BlockContainerChanged;
use crate::inventory::window::{WindowBehavior, WindowBehaviors};
use crate::inventory::{Inventory, PlayerInventory};
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntity, BlockEntityAt, BlockEntityOf, BlockEntityPlugin, BlockEntitySyncPlugin, Destroyed, block_entity_at};
use crate::level::{Dimension, DimensionAccess, DimensionAccessMut, DimensionId, Dimensions, DimensionsMut, LevelSoundRequest};
use crate::player::gamemode::Gamemode;
use crate::protocol::{BedrockProtocol, PacketReceived, PacketRoutingAppExt};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::server::ServerState;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::LecternUpdatePacket;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Entity, Insert, Query, Res, ResMut, World};
use bevy_ecs::schedule::IntoScheduleConfigs;
use chorus_vanilla_data::window_kind;
use glam::{IVec3, Vec3};
use std::sync::Arc;

pub use chorus_game::world::lectern::*;

const WRITABLE_BOOK: &str = "minecraft:writable_book";
const WRITTEN_BOOK: &str = "minecraft:written_book";
const SOUND_BOOK_PUT: &str = "item.book.put";
const PAGE_TURN_DELAY: u64 = 1;
const PAGE_TURN_PRIORITY: i8 = 0;

pub struct LecternWindow;

fn lectern_at(world: &World, window: Entity) -> Option<&Lectern> {
    let BlockWindow(key) = world.get::<BlockWindow>(window)?;
    world.get::<Lectern>(block_entity_at(world, key.dimension, key.position)?)
}

impl WindowBehavior for LecternWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Lectern
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
        false
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        lectern_at(world, window).is_some()
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        is_valid(world, window) && lectern_at(world, window).is_some()
    }

    fn inventory(&self, _world: &World, _window: Entity) -> Option<Inventory> {
        Some(Inventory::new(0))
    }

    fn commit(&self, _world: &mut World, _window: Entity, _edited: Inventory) {}

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        crate::inventory::block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        crate::inventory::block_window::close_packets(self.container_type(), world, window)
    }
}

pub struct LecternPlugin;

impl Plugin for LecternPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            BlockEntityPlugin::<LecternComponent, Lectern>::new(Lectern::load, Lectern::save),
            BlockEntitySyncPlugin::<Lectern>::default(),
        ))
        .route_play_packet::<LecternUpdatePacket<BedrockProtocol>>()
        .add_observer(drop_book);
        app.world_mut().resource_mut::<WindowBehaviors>().register(window_kind::LECTERN, Arc::new(LecternWindow));
        app.add_systems(Players, (use_lectern, punch_lectern, turn_page).in_set(PlayerStage::Act));
    }
}

fn is_book(items: &ItemRegistry, stack: &ItemStack) -> bool {
    items.identifier(stack.id).is_some_and(|name| name == WRITABLE_BOOK || name == WRITTEN_BOOK)
}

fn eject(commands: &mut Commands, server_state: &mut ServerState, book: &ItemStack, position: IVec3, dimension: DimensionId) {
    spawn_item(commands, server_state, ItemEntity::new(book.clone()), position.as_vec3() + Vec3::splat(0.5), dimension);
}

fn drop_book(
    destroyed: On<Insert<Destroyed>>,
    lecterns: Query<(&Lectern, &BlockEntity, &BlockEntityOf)>,
    dimensions: Query<&Dimension>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Ok((lectern, at, of)) = lecterns.get(destroyed.entity) else { return };
    let Ok(dimension) = dimensions.get(of.0) else { return };
    eject(&mut commands, &mut server_state, &lectern.book, at.pos, dimension.id());
}

fn is_lectern(blocks: &BlockRegistry, level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3) -> bool {
    level
        .get_block(dimension, position.into(), 0)
        .is_some_and(|block| blocks.component::<LecternComponent>(block).is_some())
}

#[allow(clippy::too_many_arguments)]
fn use_lectern(
    mut uses: MessageReader<BlockUsed>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    level: Dimensions,
    at: BlockEntityAt,
    lecterns: Query<&Lectern>,
    mut players: Query<(&mut PlayerInventory, &Gamemode)>,
    mut windows: MessageWriter<BlockWindowRequest>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut changed: MessageWriter<BlockContainerChanged>,
    mut commands: Commands,
) {
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let Some(entity) = at.get(dimension, position).filter(|_| is_lectern(&blocks, &level, dimension, position)) else {
            continue;
        };
        let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) else { continue };
        if !gamemode.allows_interaction() {
            continue;
        }
        if lecterns.contains(entity) {
            windows.write(BlockWindowRequest {
                entity: message.entity,
                dimension,
                position,
            });
            continue;
        }
        let held = inventory.held_item().clone();
        if !is_book(&items, &held) {
            continue;
        }
        commands.entity(entity).insert(Lectern::new(ItemStack { count: 1, ..held }));
        if *gamemode != Gamemode::Creative {
            consume_held_item(&mut inventory);
        }
        sounds.write(LevelSoundRequest {
            dimension,
            name: SOUND_BOOK_PUT.into(),
            position: position.as_vec3() + Vec3::splat(0.5),
            data: 0,
            source: None,
        });
        changed.write(BlockContainerChanged { dimension_id: dimension, position });
    }
}

#[allow(clippy::too_many_arguments)]
fn punch_lectern(
    mut actions: MessageReader<BlockActionRequest>,
    blocks: Res<BlockRegistry>,
    level: Dimensions,
    at: BlockEntityAt,
    lecterns: Query<&Lectern>,
    players: Query<(&DimensionId, &Transform, &Gamemode)>,
    mut server_state: ResMut<ServerState>,
    mut changed: MessageWriter<BlockContainerChanged>,
    mut commands: Commands,
) {
    for action in actions.read().filter(|action| action.action == BlockAction::StartBreak) {
        let Ok((&dimension, transform, gamemode)) = players.get(action.entity) else { continue };
        if !gamemode.allows_interaction() || !within_reach(transform, action.position) || !is_lectern(&blocks, &level, dimension, action.position) {
            continue;
        }
        let Some(entity) = at.get(dimension, action.position) else { continue };
        let Ok(lectern) = lecterns.get(entity) else { continue };
        eject(&mut commands, &mut server_state, &lectern.book, action.position, dimension);
        commands.entity(entity).remove::<Lectern>();
        changed.write(BlockContainerChanged {
            dimension_id: dimension,
            position: action.position,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn turn_page(
    mut packets: MessageReader<PacketReceived<LecternUpdatePacket<BedrockProtocol>>>,
    blocks: Res<BlockRegistry>,
    mut level: DimensionsMut,
    at: BlockEntityAt,
    mut lecterns: Query<&mut Lectern>,
    players: Query<(&DimensionId, &Transform, &Gamemode)>,
    mut changed: MessageWriter<BlockContainerChanged>,
) {
    for received in packets.read() {
        let Ok((&dimension, transform, gamemode)) = players.get(received.entity) else { continue };
        let packet = &received.packet;
        let target = &packet.position_of_lectern_to_update;
        let position = IVec3::new(target.x, target.y, target.z);
        if !gamemode.allows_interaction() || !within_reach(transform, position) || !is_lectern(&blocks, &level, dimension, position) {
            continue;
        }
        let Some(entity) = at.get(dimension, position) else { continue };
        let Ok(mut lectern) = lecterns.get_mut(entity) else { continue };
        if !lectern.turn_to(i32::from(packet.new_page_to_show)) {
            continue;
        }
        if let Some(target) = level.dimension_mut(dimension) {
            target.schedule_tick_with_priority(position, PAGE_TURN_DELAY, PAGE_TURN_PRIORITY);
        }
        changed.write(BlockContainerChanged { dimension_id: dimension, position });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::block_entity::{reconcile_block_entities, stored_nbt, track_block_entity_chunks};
    use crate::level::levels;

    const AT: IVec3 = IVec3::new(4, 10, 4);

    fn book_tag(pages: usize) -> nbtx::Compound {
        let mut book = nbtx::Compound::new();
        book.insert("Name".into(), nbtx::Value::String(WRITTEN_BOOK.into()));
        book.insert("Count".into(), nbtx::Value::Byte(1));
        book.insert("Damage".into(), nbtx::Value::Short(0));
        let mut user = nbtx::Compound::new();
        let entries = (0..pages)
            .map(|index| {
                let mut page = nbtx::Compound::new();
                page.insert("text".into(), nbtx::Value::String(format!("page {index}").into()));
                page
            })
            .collect::<Vec<_>>();
        user.insert("pages".into(), nbtx::Value::List(nbtx::ValueList::Compound(entries)));
        book.insert("tag".into(), nbtx::Value::Compound(user));
        book
    }

    fn lectern_world(stored: Option<nbtx::Compound>) -> World {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = crate::tests::flat_dimension(&blocks);
        let lectern = blocks.get_block_id("minecraft:lectern").unwrap();
        assert!(level.set_block(AT.into(), 0, lectern));
        if let Some(extra) = stored {
            let mut tag = blocks
                .component::<crate::block::component::block_entity_component::BlockEntityComponent>(lectern)
                .unwrap()
                .base_tag(AT.x, AT.y, AT.z);
            tag.extend(extra);
            crate::tests::store_block_entity(&mut level, AT, tag);
        }
        let mut app = App::new();
        app.add_plugins((
            BlockEntityPlugin::<LecternComponent, Lectern>::new(Lectern::load, Lectern::save),
            BlockEntitySyncPlugin::<Lectern>::default(),
        ))
        .add_observer(drop_book);
        let mut world = std::mem::take(app.world_mut());
        crate::tests::spawn_level(&mut world, level);
        world.insert_resource(ItemRegistry::vanilla());
        world.insert_resource(blocks);
        world.insert_resource(ServerState::new());
        track_block_entity_chunks(&mut world);
        world
    }

    fn stored_lectern(page: i32, total: i32, pages: usize) -> nbtx::Compound {
        let mut tag = nbtx::Compound::new();
        tag.insert("hasBook".into(), nbtx::Value::Byte(1));
        tag.insert("page".into(), nbtx::Value::Int(page));
        tag.insert("totalPages".into(), nbtx::Value::Int(total));
        tag.insert("book".into(), nbtx::Value::Compound(book_tag(pages)));
        tag
    }

    #[test]
    fn a_stored_book_loads_saves_unchanged_and_drops_when_the_lectern_goes() {
        let stored = stored_lectern(3, 8, 8);
        let mut world = lectern_world(Some(stored.clone()));
        let entity = block_entity_at(&world, DimensionId(0), AT).expect("the lectern has a block entity");
        let lectern = world.get::<Lectern>(entity).expect("the book loads");
        assert_eq!((lectern.page, lectern.total_pages), (3, 8));
        let saved = stored_nbt(&mut world, entity).expect("the lectern saves");
        for key in ["hasBook", "page", "totalPages", "book"] {
            assert_eq!(saved.get(key.as_bytes()), stored.get(key.as_bytes()), "{key}");
        }

        let air = world.resource::<BlockRegistry>().air();
        assert!(levels::dimension_mut(&mut world, DimensionId(0)).unwrap().set_block(AT.into(), 0, air));
        reconcile_block_entities(&mut world);
        let written = world.resource::<ItemRegistry>().get(WRITTEN_BOOK).unwrap();
        let mut dropped = world.query::<&ItemEntity>();
        assert_eq!(dropped.iter(&world).map(|item| item.stack().id).collect::<Vec<_>>(), vec![written]);
    }

    #[test]
    fn a_lectern_without_a_stored_book_has_none_and_drops_nothing() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).expect("the lectern has a block entity");
        assert!(world.get::<Lectern>(entity).is_none());
        let air = world.resource::<BlockRegistry>().air();
        assert!(levels::dimension_mut(&mut world, DimensionId(0)).unwrap().set_block(AT.into(), 0, air));
        reconcile_block_entities(&mut world);
        assert_eq!(world.query::<&ItemEntity>().iter(&world).count(), 0);
    }

    #[test]
    fn a_placed_book_counts_its_pages_and_saves_with_the_vanilla_keys() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let stored = stored_lectern(0, 6, 6);
        let book = {
            let id = world.resource::<ItemRegistry>().get(WRITTEN_BOOK).unwrap();
            let Some(nbtx::Value::Compound(user)) = book_tag(6).get("tag".as_bytes()).cloned() else {
                unreachable!()
            };
            ItemStack {
                id,
                count: 1,
                data: Some(Box::new(crate::item::item_data::ItemData {
                    extra: Some(nbtx::Value::Compound(user)),
                    ..Default::default()
                })),
                ..ItemStack::default()
            }
        };
        assert_eq!(page_count(&book), 6);
        world.entity_mut(entity).insert(Lectern::new(book));
        let saved = stored_nbt(&mut world, entity).expect("the lectern saves");
        assert_eq!(saved.get("totalPages".as_bytes()), stored.get("totalPages".as_bytes()));
        assert_eq!(saved.get("page".as_bytes()), stored.get("page".as_bytes()));
        assert_eq!(saved.get("hasBook".as_bytes()), stored.get("hasBook".as_bytes()));
        assert!(matches!(saved.get("book".as_bytes()), Some(nbtx::Value::Compound(book)) if book.get("Name".as_bytes()) == Some(&nbtx::Value::String(WRITTEN_BOOK.into()))));
    }

    #[test]
    fn only_pages_inside_the_book_and_different_from_the_current_one_can_be_turned_to() {
        let mut lectern = Lectern::new(ItemStack::air());
        lectern.total_pages = 4;
        assert!(!lectern.turn_to(0));
        assert!(!lectern.turn_to(4));
        assert!(!lectern.turn_to(-1));
        assert!(lectern.turn_to(3));
        assert_eq!(lectern.page, 3);
    }

    #[test]
    fn the_comparator_signal_follows_the_page_fraction_of_the_spreads() {
        let at = |page, total_pages| {
            let mut lectern = Lectern::new(ItemStack::air());
            lectern.page = page;
            lectern.total_pages = total_pages;
            lectern.comparator_signal()
        };
        assert_eq!(at(0, 2), 15);
        assert_eq!(at(0, 8), 1);
        assert_eq!(at(3, 8), 15);
        assert_eq!(at(1, 8), 5);
    }

    fn written_book(world: &World, pages: usize) -> ItemStack {
        let id = world.resource::<ItemRegistry>().get(WRITTEN_BOOK).unwrap();
        let Some(nbtx::Value::Compound(user)) = book_tag(pages).get("tag".as_bytes()).cloned() else {
            unreachable!()
        };
        ItemStack {
            id,
            count: 1,
            data: Some(Box::new(crate::item::item_data::ItemData {
                extra: Some(nbtx::Value::Compound(user)),
                ..Default::default()
            })),
            ..ItemStack::default()
        }
    }

    fn player(world: &mut World, held: ItemStack) -> Entity {
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, held);
        world.spawn((Transform::at(AT.as_vec3()), DimensionId(0), Gamemode::Survival, inventory)).id()
    }

    fn start(world: &mut World) {
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<LecternUpdatePacket<BedrockProtocol>>>>();
        world.init_resource::<bevy_ecs::message::Messages<BlockContainerChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<BlockUsed>>();
        world.init_resource::<bevy_ecs::message::Messages<BlockWindowRequest>>();
        world.init_resource::<bevy_ecs::message::Messages<LevelSoundRequest>>();
        world.init_resource::<bevy_ecs::message::Messages<BlockActionRequest>>();
    }

    fn turn(world: &mut World, player: Entity, page: i8) {
        use bevy_ecs::system::RunSystemOnce;
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<LecternUpdatePacket<BedrockProtocol>>>>().clear();
        world.write_message(PacketReceived {
            entity: player,
            sequence: 0,
            packet: LecternUpdatePacket::<BedrockProtocol> {
                new_page_to_show: page,
                total_pages: 0,
                position_of_lectern_to_update: crate::inventory::block_window::block_position(AT),
            },
        });
        world.run_system_once(turn_page).unwrap();
    }

    #[test]
    fn a_page_turn_moves_the_page_schedules_a_redstone_pulse_and_refreshes_comparators() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let book = written_book(&world, 6);
        world.entity_mut(entity).insert(Lectern::new(book));
        start(&mut world);
        let reader = player(&mut world, ItemStack::air());
        turn(&mut world, reader, 4);
        assert_eq!(world.get::<Lectern>(entity).map(|lectern| lectern.page), Some(4));
        let dimension = levels::dimension(&world, DimensionId(0)).unwrap();
        assert!(dimension.is_tick_scheduled(AT), "the pulse tick is scheduled");
        assert_eq!(world.resource::<bevy_ecs::message::Messages<BlockContainerChanged>>().len(), 1);
    }

    #[test]
    fn a_page_turn_outside_the_book_or_to_the_same_page_does_nothing() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let book = written_book(&world, 6);
        world.entity_mut(entity).insert(Lectern::new(book));
        start(&mut world);
        let reader = player(&mut world, ItemStack::air());
        for page in [0, 6, -1] {
            turn(&mut world, reader, page);
        }
        assert_eq!(world.get::<Lectern>(entity).map(|lectern| lectern.page), Some(0));
        let dimension = levels::dimension(&world, DimensionId(0)).unwrap();
        assert!(!dimension.is_tick_scheduled(AT), "no pulse was scheduled");
        assert_eq!(world.resource::<bevy_ecs::message::Messages<BlockContainerChanged>>().len(), 0);
    }

    #[test]
    fn a_page_turn_from_a_player_out_of_reach_is_ignored() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let book = written_book(&world, 6);
        world.entity_mut(entity).insert(Lectern::new(book));
        start(&mut world);
        let reader = player(&mut world, ItemStack::air());
        world.get_mut::<Transform>(reader).unwrap().position = AT.as_vec3() + Vec3::new(40.0, 0.0, 0.0);
        turn(&mut world, reader, 3);
        assert_eq!(world.get::<Lectern>(entity).map(|lectern| lectern.page), Some(0));
    }

    #[test]
    fn using_an_empty_lectern_with_a_book_places_one_and_using_it_with_a_book_opens_the_window() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = lectern_world(None);
        start(&mut world);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let book = written_book(&world, 4);
        let reader = player(&mut world, ItemStack { count: 2, ..book });
        let used = BlockUsed {
            entity: reader,
            dimension: DimensionId(0),
            position: AT,
            face: 1,
            click_position: Vec3::splat(0.5),
        };
        world.write_message(used);
        world.run_system_once(use_lectern).unwrap();
        assert_eq!(world.get::<Lectern>(entity).map(|lectern| lectern.total_pages), Some(4));
        assert_eq!(world.get::<PlayerInventory>(reader).unwrap().held_item().count, 1);
        assert_eq!(world.resource::<bevy_ecs::message::Messages<BlockWindowRequest>>().len(), 0);
        world.resource_mut::<bevy_ecs::message::Messages<BlockUsed>>().clear();
        world.write_message(used);
        world.run_system_once(use_lectern).unwrap();
        assert_eq!(world.resource::<bevy_ecs::message::Messages<BlockWindowRequest>>().len(), 1);
        assert_eq!(world.get::<PlayerInventory>(reader).unwrap().held_item().count, 1);
    }

    #[test]
    fn punching_a_lectern_ejects_its_book() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = lectern_world(None);
        start(&mut world);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let book = written_book(&world, 4);
        world.entity_mut(entity).insert(Lectern::new(book));
        let puncher = player(&mut world, ItemStack::air());
        world.write_message(BlockActionRequest {
            entity: puncher,
            action: BlockAction::StartBreak,
            position: AT,
            face: 1,
            slot: None,
            predicted: false,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        });
        world.run_system_once(punch_lectern).unwrap();
        world.flush();
        assert!(world.get::<Lectern>(entity).is_none());
        assert_eq!(world.query::<&ItemEntity>().iter(&world).count(), 1);
    }

    #[test]
    fn the_lectern_window_opens_only_while_the_lectern_holds_a_book() {
        let mut world = lectern_world(None);
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let key = crate::world::block_entity::BlockEntityKey::new(DimensionId(0), AT);
        let window = world.spawn(BlockWindow(key)).id();
        assert!(!LecternWindow.open(&mut world, window));
        let book = written_book(&world, 4);
        world.entity_mut(entity).insert(Lectern::new(book));
        assert!(LecternWindow.open(&mut world, window));
        assert!(matches!(LecternWindow.container_type(), ContainerType::Lectern));
        world.entity_mut(entity).remove::<Lectern>();
        assert!(!LecternWindow.open(&mut world, window));
    }

    #[test]
    fn the_client_form_carries_the_page_so_every_nearby_viewer_is_refreshed() {
        let world = lectern_world(Some(stored_lectern(5, 8, 8)));
        let entity = block_entity_at(&world, DimensionId(0), AT).unwrap();
        let client = world.get::<crate::level::block_entity::ClientNbt>(entity).unwrap().bytes().to_vec();
        let nbtx::Value::Compound(tag) = nbtx::from_varint_bytes::<nbtx::Value>(&mut client.as_slice()).unwrap() else {
            panic!("the client form is a compound");
        };
        assert_eq!(tag.get("page".as_bytes()), Some(&nbtx::Value::Int(5)));
        assert_eq!(tag.get("totalPages".as_bytes()), Some(&nbtx::Value::Int(8)));
    }
}
