use super::{AuthoritativeMovement, MovementPlugin};
use crate::Tick;
use crate::level::Level;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::r#impl::flat::{FlatGenerator, FlatLayer};
use crate::movement::{InputFlags, MovementInput};
use crate::network::handler::play::PlayerInputMessage;
use crate::player::gamemode::Gamemode;
use crate::player::{Player, PlayerTeleportMessage};
use crate::registry::block_registry::BlockRegistry;
use crate::server::ServerState;
use crate::server_auth::config::{MovementMode, ServerAuthConfig};
use crate::server_auth::movement::message::{MovementCorrectionMessage, MovementInputMessage};
use bevy_ecs::message::Messages;
use bevy_ecs::schedule::SingleThreadedExecutor;
use glam::{Vec2, Vec3};
use std::time::{Duration, Instant};

const TICKS: u64 = 4000;
const CLIENT_SPEED_FACTOR: f32 = 1.5;
const FLY_STEP: f32 = 0.45;

fn flat_level(blocks: &BlockRegistry) -> Level {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    let mut level = Level::in_memory("bench", 0);
    let dimension = level.insert_dimension(
        DimensionType::Overworld,
        FlatGenerator {
            layers: vec![
                FlatLayer {
                    block_id: id("minecraft:stone"),
                    height: 3,
                },
                FlatLayer {
                    block_id: id("minecraft:grass_block"),
                    height: 1,
                },
            ],
            biome: 1,
            air_id: id("minecraft:air"),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        },
    );
    for x in -2..3 {
        for z in -2..3 {
            dimension.request_chunk(x, z);
        }
    }
    let mut loaded = 0;
    while loaded < 25 {
        loaded += dimension.tick().len();
        std::thread::yield_now();
    }
    level
}

struct EventCounter(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for EventCounter {
    fn on_event(&self, _event: &tracing::Event<'_>, _context: tracing_subscriber::layer::Context<'_, S>) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

#[test]
#[ignore]
fn flying_player_under_constant_corrections() {
    let events = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let _guard = {
        use tracing_subscriber::Layer as _;
        use tracing_subscriber::layer::SubscriberExt;
        let subscriber = tracing_subscriber::registry().with(EventCounter(events.clone()).with_filter(tracing_subscriber::filter::LevelFilter::DEBUG));
        #[cfg(feature = "profile")]
        let subscriber = subscriber.with(crate::profiler::layer());
        tracing::subscriber::set_default(subscriber)
    };
    let mut blocks = BlockRegistry::new();
    blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
    let level = flat_level(&blocks);

    let mut app = bevy_app::App::new();
    let mut config = ServerAuthConfig::default();
    config.movement.mode = MovementMode::Vanilla;
    app.insert_resource(config)
        .insert_resource(crate::core::config::ServerConfig::default())
        .insert_resource(ServerState::default())
        .insert_resource(blocks)
        .insert_resource(level)
        .add_message::<PlayerTeleportMessage>()
        .add_message::<PlayerInputMessage>()
        .add_plugins(MovementPlugin);
    app.edit_schedule(Tick, |schedule| {
        schedule.set_executor(SingleThreadedExecutor::new());
    });

    let survival = std::env::var_os("BENCH_SURVIVAL").is_some();
    let start = Vec3::new(8.5, if survival { 4.0 } else { 20.0 }, 8.5);
    let entity = app
        .world_mut()
        .spawn((
            Player,
            crate::entity::components::transform::Transform {
                position: start + Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0),
                ..Default::default()
            },
            crate::player::identity::PlayerIdentity::new("Bench".into(), String::new(), None),
            if survival { Gamemode::Survival } else { Gamemode::Creative },
        ))
        .id();
    app.world_mut().flush();

    let mut samples = Vec::with_capacity(TICKS as usize);
    let mut corrections = 0usize;
    let mut client = start;
    for tick in 1..=TICKS {
        client.z += FLY_STEP * CLIENT_SPEED_FACTOR;
        let flags = InputFlags {
            start_flying: tick == 1 && !survival,
            sprinting: survival,
            start_sprinting: survival && tick == 1,
            ..InputFlags::default()
        };
        let input = MovementInput {
            eye_position: client + Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0),
            rotation: Vec2::ZERO,
            move_vector: Vec2::new(0.0, 1.0),
            delta: Vec3::new(0.0, 0.0, FLY_STEP * CLIENT_SPEED_FACTOR),
            tick,
            flags,
        };
        app.world_mut().resource_mut::<Messages<MovementInputMessage>>().write(MovementInputMessage { entity, input });
        let started = Instant::now();
        app.world_mut().run_schedule(Tick);
        samples.push(started.elapsed());
        let mut messages = app.world_mut().resource_mut::<Messages<MovementCorrectionMessage>>();
        corrections += messages.len();
        messages.update();
        app.world_mut().resource_mut::<Messages<PlayerInputMessage>>().update();
        app.world_mut().resource_mut::<Messages<PlayerTeleportMessage>>().update();
        app.world_mut().resource_mut::<Messages<MovementInputMessage>>().update();
    }

    let trace = &app.world().get::<AuthoritativeMovement>(entity).unwrap().trace;
    samples.sort_unstable();
    let total: Duration = samples.iter().sum();
    println!(
        "ticks {TICKS}, corrections {corrections}, trace corrections {}; Tick schedule avg {:?} p50 {:?} p99 {:?} max {:?}",
        trace.corrections(),
        total / TICKS as u32,
        percentile(&samples, 50),
        percentile(&samples, 99),
        samples[samples.len() - 1]
    );
    println!("debug events {}", events.load(std::sync::atomic::Ordering::Relaxed));
    #[cfg(feature = "profile")]
    println!("{}", crate::profiler::report().render());
}
