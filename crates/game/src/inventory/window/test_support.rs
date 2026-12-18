use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::inventory_component::InventoryComponent;
use crate::chat::PlayerTextRequest;
use crate::core::config::NetworkLimitsConfig;
use crate::entity::components::transform::Transform;
use crate::inventory::block_window::{self, BlockWindowRequest, open_block_windows};
use crate::inventory::container::{ChestPair, Container, StoredExperience, drop_container_items, unpair_destroyed_chest};
use crate::inventory::window::{
    BlockEventRequest, ContainerViewed, CraftingGridChanged, OpenWindows, Window, WindowBehavior, WindowBehaviors, WindowCloseRequest, WindowClosed, WindowOpened, close_invalid_windows,
    close_leaving_windows, despawn_closed_windows, handle_window_close_requests, settle_closed_ui, settle_closed_windows,
};
use crate::inventory::{EnderChest, Inventory, InventoryActivity, PlayerInventory, UI_LARGE_GRID};
use crate::item::item_stack::ItemStack;
use crate::level::Dimension;
use crate::level::block_entity::{BlockEntityPlugin, reconcile_block_entities, track_block_entity_chunks};
use crate::level::{BlockUpdated, DimensionId, LevelSoundRequest};
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::login::LoginConfig;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::network::transport::SessionId;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::server::ServerState;
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::{ContainerEnumName, ContainerType};
use bevy_app::App;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::prelude::{Entity, IntoScheduleConfigs, Query, Schedule, World};
use bevy_ecs::system::RunSystemOnce;
use glam::{IVec3, Vec3};
use std::ops::Range;
use std::sync::Arc;

pub struct LargeGridWindow;

impl WindowBehavior for LargeGridWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Workbench
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn ui_slots(&self) -> &'static [Range<usize>] {
        std::slice::from_ref(&UI_LARGE_GRID)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, _stack: &ItemStack) -> bool {
        UI_LARGE_GRID.contains(&slot)
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn open(&self, _world: &mut World, _window: Entity) -> bool {
        true
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
    }

    fn inventory(&self, _world: &World, _window: Entity) -> Option<Inventory> {
        Some(Inventory::new(0))
    }

    fn commit(&self, _world: &mut World, _window: Entity, _edited: Inventory) {}

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

pub const SPOT: IVec3 = IVec3::new(4, 10, 4);

pub struct Harness {
    pub world: World,
    requests: Schedule,
    update: Schedule,
    cleanup: Schedule,
}

fn session() -> Session {
    Session::new(
        Entity::PLACEHOLDER,
        SessionId {
            transport: "test",
            key: Arc::from("player"),
            encryption: false,
        },
        LoginConfig {
            options: LoginOptions::default(),
            settings: NetworkSettings::default(),
            encryption: false,
        },
        &NetworkLimitsConfig::default(),
    )
}

fn init<T: Message>(world: &mut World) {
    world.init_resource::<Messages<T>>();
}

impl Harness {
    pub fn new(level: impl FnOnce(&BlockRegistry) -> Dimension, windows: WindowBehaviors) -> Self {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut app = App::new();
        app.add_plugins((
            BlockEntityPlugin::<InventoryComponent, Container>::new(Container::load, Container::save),
            BlockEntityPlugin::<InventoryComponent, ChestPair>::new(ChestPair::load, ChestPair::save),
            BlockEntityPlugin::<FurnaceComponent, StoredExperience>::new(StoredExperience::load, StoredExperience::save),
        ))
        .add_observer(drop_container_items)
        .add_observer(unpair_destroyed_chest);
        let mut world = std::mem::take(app.world_mut());
        world.insert_resource(ServerState::new());
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let recipes = RecipeRegistry::vanilla(world.resource::<ItemRegistry>());
        crate::block_edit::tests::spawn_level(&mut world, level(&blocks));
        world.insert_resource(blocks);
        world.insert_resource(recipes);
        world.insert_resource(windows);
        track_block_entity_chunks(&mut world);
        init::<BlockWindowRequest>(&mut world);
        init::<WindowOpened>(&mut world);
        init::<WindowClosed>(&mut world);
        init::<WindowCloseRequest>(&mut world);
        init::<InventoryActivity>(&mut world);
        init::<CraftingGridChanged>(&mut world);
        init::<PlayerTextRequest>(&mut world);
        init::<BlockEventRequest>(&mut world);
        init::<ContainerViewed>(&mut world);
        init::<BlockUpdated>(&mut world);
        init::<LevelSoundRequest>(&mut world);
        init::<PlayerConnectionChanged>(&mut world);
        init::<SessionStateChanged>(&mut world);
        let mut requests = Schedule::default();
        requests.add_systems(handle_window_close_requests);
        let mut update = Schedule::default();
        update.add_systems(
            (
                reconcile_block_entities,
                close_leaving_windows,
                close_invalid_windows,
                open_block_windows,
                settle_closed_windows,
                settle_closed_ui,
            )
                .chain(),
        );
        let mut cleanup = Schedule::default();
        cleanup.add_systems(despawn_closed_windows);
        Self { world, requests, update, cleanup }
    }

    pub fn viewer_at(&mut self, at: Vec3) -> Entity {
        let viewer = self
            .world
            .spawn((
                session(),
                Transform::at(at),
                ChunkView::default(),
                PlayerInventory::default(),
                Gamemode::Survival,
                EnderChest::default(),
                DimensionId(0),
            ))
            .id();
        self.world
            .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                for mut session in &mut sessions {
                    if session.get_state() != SessionState::Play {
                        session.set_state(SessionState::Play, &mut writer);
                    }
                }
            })
            .expect("sessions enter play");
        viewer
    }

    pub fn viewer_near(&mut self, position: IVec3) -> Entity {
        self.viewer_at(position.as_vec3() + Vec3::new(0.5, 1.0, 0.5))
    }

    pub fn request_open(&mut self, viewer: Entity, position: IVec3) {
        self.world.write_message(BlockWindowRequest {
            entity: viewer,
            dimension: DimensionId(0),
            position,
        });
    }

    pub fn open(&mut self, viewer: Entity, position: IVec3) -> Option<Entity> {
        self.request_open(viewer, position);
        self.update();
        self.window_of(viewer)
    }

    pub fn window_of(&self, viewer: Entity) -> Option<Entity> {
        self.world.get::<OpenWindows>(viewer).and_then(OpenWindows::current)
    }

    pub fn open_window(&self, viewer: Entity) -> Option<Window> {
        self.window_of(viewer).and_then(|window| self.world.get::<Window>(window).cloned())
    }

    pub fn requests(&mut self) {
        self.requests.run(&mut self.world);
    }

    pub fn update(&mut self) {
        self.update.run(&mut self.world);
    }

    pub fn cleanup(&mut self) {
        self.cleanup.run(&mut self.world);
    }

    pub fn tick(&mut self) {
        self.requests();
        self.update();
        self.cleanup();
    }

    pub fn closed(&self) -> Vec<WindowClosed> {
        self.world.resource::<Messages<WindowClosed>>().iter_current_update_messages().cloned().collect()
    }

    pub fn events(&self) -> Vec<(IVec3, i32)> {
        self.world
            .resource::<Messages<BlockEventRequest>>()
            .iter_current_update_messages()
            .map(|event| (event.position, event.value))
            .collect()
    }

    pub fn viewers(&self) -> Vec<usize> {
        self.world.resource::<Messages<ContainerViewed>>().iter_current_update_messages().map(|viewed| viewed.viewers).collect()
    }

    pub fn stack(&self, name: &str, count: u16) -> ItemStack {
        ItemStack {
            id: self.world.resource::<ItemRegistry>().get(name).expect("item exists"),
            count,
            ..ItemStack::default()
        }
    }
}
