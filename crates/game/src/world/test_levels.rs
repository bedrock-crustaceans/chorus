use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::Dimension;
use crate::level::generator::stock::void::VoidGenerator;
use crate::level::world_state::WorldState;
use crate::level::{DefaultLevel, DimensionId, InLevel, Level};
use crate::network::session::Session;
use crate::network::session::login::LoginConfig;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::network::transport::SessionId;
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::prelude::{Entity, Query};
use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use std::sync::Arc;

pub const FIRST: DimensionId = DimensionId(0);
pub const SECOND: DimensionId = DimensionId(1000);

fn void_dimension(id: DimensionId) -> Dimension {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let definition = DimensionType::Overworld.definition();
    let generator = VoidGenerator {
        biome: 1,
        air_id: 0,
        min_sub_chunk_y: definition.min_sub_chunk_y(),
        sub_chunk_count: definition.sub_chunk_count(),
    };
    Dimension::new(DimensionType::Overworld, generator).with_world_id(id)
}

pub fn spawn_level(world: &mut World, id: DimensionId, state: WorldState) -> Entity {
    let level = world.spawn((Level::in_memory("test", 0), state)).id();
    spawn_dimension(world, id, level);
    level
}

pub fn spawn_dimension(world: &mut World, id: DimensionId, level: Entity) {
    world.spawn((void_dimension(id), InLevel(level)));
}

pub fn two_levels() -> (World, Entity, Entity) {
    let mut world = World::new();
    world.init_resource::<Messages<SessionStateChanged>>();
    let first = spawn_level(&mut world, FIRST, WorldState::default());
    world.insert_resource(DefaultLevel(first));
    let second = spawn_level(&mut world, SECOND, WorldState::default());
    (world, first, second)
}

pub fn play_session(world: &mut World, dimension: DimensionId) -> Entity {
    let session = Session::new(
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
        &crate::core::config::NetworkLimitsConfig::default(),
    );
    let player = world.spawn((session, dimension)).id();
    world
        .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
            for mut session in &mut sessions {
                session.set_state(SessionState::Play, &mut writer);
            }
        })
        .expect("sessions enter play");
    world.get_mut::<Session>(player).unwrap().take_outgoing();
    player
}
