use crate::core::config::{Config, ConfigPlugin, LevelConfig, NetworkLimitsConfig, PermissionConfig, ServerConfig, Threads};
use crate::core::permission::PermissionLevel;
use crate::core::schedule::{Scheduler, Tick, TickClock, run_tasks};
use crate::entity::components::actor_id::ActorId;
use crate::level::dimension_type::DimensionType;
use crate::level::light::LightTable;
use crate::level::{DefaultLevel, Dimension, InLevel, Level, levels};
use crate::network::handler::RawPacketReceived;
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::login::LoginConfig;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::network::transport::{SendBatchRequest, SessionId};
use crate::player::Player;
use crate::player::identity::PlayerIdentity;
use crate::player::skin::{PlayerAppearance, default_skin};
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::resource::PackConfig;
use crate::world::behavior::RandomTickRng;
use crate::world::chunks::ChunkPipeline;
use crate::worldgen::flat::{FlatGenerator, FlatLayer};
use crate::{DefaultPlugins, RunMode, RunnerPlugin};
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bevy_app::{App, PluginGroup, PluginGroupBuilder, RunFixedMainLoop};
use bevy_ecs::message::{MessageReader, MessageRegistry, ShouldUpdateMessages};
use bevy_ecs::prelude::{Entity, Resource, World};
use bevy_ecs::system::{ResMut, RunSystemOnce};
use glam::IVec3;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TRANSPORT: &str = "test";
const VIEW_DISTANCE: i32 = 4;
const PREGENERATED_RADIUS: i32 = VIEW_DISTANCE + 3;
const TASK_DEADLINE: Duration = Duration::from_secs(60);
pub const FLOOR_HEIGHT: u32 = 4;
pub const PLAYER_NAME: &str = "Tester";

#[derive(Resource, Default)]
struct TickRequested(bool);

#[derive(Resource, Default)]
struct Outgoing(Vec<BedrockProtocol>);

pub struct Sent {
    pub tick: u64,
    pub packet: BedrockProtocol,
}

pub struct TestApp {
    pub app: App,
    pub session: Entity,
    pub tick: u64,
    pub sent: Vec<Sent>,
}

fn config() -> Config {
    let packs = std::env::temp_dir().join("chorus-test-app");
    Config::default()
        .with(ServerConfig {
            authentication: false,
            threads: Threads::Count(1),
            ..ServerConfig::default()
        })
        .with(LevelConfig {
            view_distance: VIEW_DISTANCE,
            ..LevelConfig::default()
        })
        .with(PackConfig {
            resource_directory: packs.join("resource_packs"),
            behavior_directory: packs.join("behavior_packs"),
            ..PackConfig::default()
        })
        .with(PermissionConfig {
            default: PermissionLevel::Operator,
            ..PermissionConfig::default()
        })
}

fn flat_generator(blocks: &BlockRegistry, dimension: DimensionType, floor: &str) -> FlatGenerator {
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    FlatGenerator {
        layers: vec![FlatLayer {
            block_id: id(floor).raw(),
            height: FLOOR_HEIGHT,
        }],
        biome: 1,
        air_id: id("minecraft:air").raw(),
        min_sub_chunk_y: dimension.min_sub_chunk_y(),
        sub_chunk_count: dimension.sub_chunk_count(),
    }
}

fn spawn_flat_level(world: &mut World) {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let mut level = Level::in_memory("test", 0);
    level.set_light_table(Arc::new(LightTable::from_registry(&blocks)));
    level.spawn = IVec3::new(0, FLOOR_HEIGHT as i32, 0);
    world.insert_resource(RandomTickRng::new(level.seed as u64));
    let level = {
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));
        level
    };
    for (dimension, floor) in [
        (DimensionType::Overworld, "minecraft:stone"),
        (DimensionType::Nether, "minecraft:netherrack"),
        (DimensionType::End, "minecraft:end_stone"),
    ] {
        let dimension = world.spawn((Dimension::new(dimension, flat_generator(&blocks, dimension, floor)), InLevel(level))).id();
        world.get_mut::<Dimension>(dimension).expect("the dimension was just spawned").set_keep_loaded(true);
    }
}

fn run_requested_tick(world: &mut World) {
    if !std::mem::take(&mut world.resource_mut::<TickRequested>().0) {
        return;
    }
    world.run_schedule(Tick);
    if let Some(mut registry) = world.get_resource_mut::<MessageRegistry>() {
        registry.should_update = ShouldUpdateMessages::Ready;
    }
}

fn capture_outgoing(mut sends: MessageReader<SendBatchRequest>, mut outgoing: ResMut<Outgoing>) {
    for send in sends.read() {
        if send.id.transport != TRANSPORT {
            continue;
        }
        let batch = crate::protocol::version::decode(send.batch.data.clone(), &mut None, None, None, usize::MAX).expect("test batches decode");
        assert!(batch.undecodable.is_empty(), "the server sent undecodable packets: {:?}", batch.undecodable);
        outgoing.0.extend(batch.packets);
    }
}

fn run_tasks_until_idle(world: &mut World) {
    run_tasks(world, Instant::now() + TASK_DEADLINE);
}

fn is_generating(world: &World) -> bool {
    [DimensionType::Overworld, DimensionType::Nether, DimensionType::End]
        .into_iter()
        .any(|dimension| levels::dimension(world, dimension.into()).is_some_and(|dimension| dimension.has_pending_generation()))
}

fn settle(world: &mut World) {
    run_tasks_until_idle(world);
    while is_generating(world) {
        std::thread::yield_now();
        world.resource_mut::<Scheduler>().wake::<crate::level::level::PollGenerationTask>();
        run_tasks_until_idle(world);
    }
    while world.resource::<ChunkPipeline>().is_building() {
        std::thread::yield_now();
    }
}

impl TestApp {
    pub fn new() -> Self {
        Self::with_plugins(DefaultPlugins.build(), config())
    }

    pub fn predicted_movement() -> Self {
        let movement = crate::player::movement::MovementConfig {
            authoritative: true,
            ..Default::default()
        };
        Self::with_plugins(DefaultPlugins.build(), config().with(movement))
    }

    pub fn server_only() -> Self {
        Self::with_plugins(crate::ServerPlugins.build(), config())
    }

    pub fn without<P: bevy_app::Plugin>() -> Self {
        Self::with_plugins(DefaultPlugins.build().disable::<P>(), config())
    }

    fn with_plugins(plugins: PluginGroupBuilder, config: Config) -> Self {
        let mut app = App::new();
        app.add_plugins(
            plugins
                .set(ConfigPlugin { config: Some(config) })
                .set(RunnerPlugin { mode: RunMode::Manual })
                .set(crate::console::ConsolePlugin { stdin: false })
                .disable::<chorus_nethernet::NetherNetPlugin>()
                .disable::<crate::logger::LogPlugin>(),
        );
        spawn_flat_level(app.world_mut());
        app.init_resource::<TickRequested>()
            .init_resource::<Outgoing>()
            .add_systems(RunFixedMainLoop, run_requested_tick)
            .add_systems(bevy_app::Last, capture_outgoing);
        app.world_mut().resource_mut::<TickClock>().interval = Duration::MAX;
        app.finish();
        app.cleanup();
        app.update();
        pregenerate(app.world_mut());
        let session = connect(app.world_mut());
        Self {
            app,
            session,
            tick: 0,
            sent: Vec::new(),
        }
    }

    pub fn before_login() -> Self {
        let mut app = Self::new();
        app.session = open_session(app.app.world_mut());
        app
    }

    pub fn world(&self) -> &World {
        self.app.world()
    }

    pub fn receive(&mut self, packet: impl Into<BedrockProtocol>) {
        let entity = self.session;
        let world = self.app.world_mut();
        if let Some(mut session) = world.get_mut::<Session>(entity) {
            session.charge(1, 0, Instant::now());
        }
        world.write_message(RawPacketReceived { entity, packet: packet.into() });
    }

    pub fn tick(&mut self) {
        self.tick += 1;
        self.app.world_mut().resource_mut::<TickRequested>().0 = true;
        self.app.update();
        settle(self.app.world_mut());
        let tick = self.tick;
        let packets = std::mem::take(&mut self.app.world_mut().resource_mut::<Outgoing>().0);
        self.sent.extend(packets.into_iter().map(|packet| Sent { tick, packet }));
    }

    pub fn ticks(&mut self, count: usize) {
        for _ in 0..count {
            self.tick();
        }
    }

    pub fn session_state(&self) -> Option<SessionState> {
        self.world().get::<Session>(self.session).map(Session::get_state)
    }

    pub fn is_player(&self) -> bool {
        self.world().get::<Player>(self.session).is_some()
    }

    pub fn actor(&self) -> Option<ActorId> {
        self.world().get::<ActorId>(self.session).copied()
    }

    pub fn sent_since(&self, tick: u64) -> impl Iterator<Item = &BedrockProtocol> {
        self.sent.iter().filter(move |sent| sent.tick >= tick).map(|sent| &sent.packet)
    }
}

fn pregenerate(world: &mut World) {
    let spawn = levels::default_level(world).spawn;
    let (cx, cz) = (spawn.x >> 4, spawn.z >> 4);
    let columns: Vec<(i32, i32)> = (-PREGENERATED_RADIUS..=PREGENERATED_RADIUS)
        .flat_map(|x| (-PREGENERATED_RADIUS..=PREGENERATED_RADIUS).map(move |z| (cx + x, cz + z)))
        .collect();
    levels::dimension_mut(world, DimensionType::Overworld.into()).expect("overworld").request_chunks(&columns);
    world.resource_mut::<Scheduler>().wake::<crate::level::level::PollGenerationTask>();
    settle(world);
}

fn open_session(world: &mut World) -> Entity {
    let entity = world.spawn_empty().id();
    let session = Session::new(
        entity,
        SessionId {
            transport: TRANSPORT,
            key: Arc::from("player"),
            encryption: false,
        },
        LoginConfig {
            options: LoginOptions::default(),
            settings: NetworkSettings::default(),
            encryption: false,
        },
        &NetworkLimitsConfig::default(),
    );
    world.entity_mut(entity).insert(session);
    entity
}

fn connect(world: &mut World) -> Entity {
    let entity = open_session(world);
    let identity = PlayerIdentity::new(PLAYER_NAME.to_string(), String::new(), None);
    let appearance = PlayerAppearance {
        uuid: identity.uuid(),
        skin: default_skin(),
        play_fab_id: String::new(),
        device_id: String::new(),
    };
    world.entity_mut(entity).insert((identity, appearance));
    world
        .run_system_once(
            move |mut sessions: bevy_ecs::prelude::Query<&mut Session>,
                  mut states: bevy_ecs::prelude::MessageWriter<SessionStateChanged>,
                  mut connections: bevy_ecs::prelude::MessageWriter<PlayerConnectionChanged>| {
                let mut session = sessions.get_mut(entity).expect("test session");
                session.set_state(SessionState::Resource, &mut states);
                connections.write(PlayerConnectionChanged::Login {
                    entity,
                    name: PLAYER_NAME.to_string(),
                    xuid: String::new(),
                });
            },
        )
        .expect("the test session logs in");
    entity
}

mod session;
