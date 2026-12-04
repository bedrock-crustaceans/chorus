use crate::core::config::{AppConfigExt, ConfigPlugin, LevelConfig, LogConfig, NetworkConfig, PackConfig, PermissionConfig, RedstoneConfig, ServerConfig};
use bevy_app::{App, AppExit, Plugin, PluginsState, PreStartup, RunFixedMainLoop, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use std::time::{Duration, Instant};
use tracing::{info, warn};

pub mod actor;
pub mod chat;
pub mod command;
pub mod console;
pub mod debug;
pub mod form;
pub mod format;
pub mod logger;
pub mod loot;
pub mod network;
pub mod player;
pub mod redstone;
pub mod registry;
pub mod resource;
pub mod save;
pub mod schedule;
pub mod server;
pub mod server_auth;
pub mod vanilla;
pub mod world;

pub mod block {
    pub use chorus_block::*;
}

pub mod core {
    pub use chorus_core::*;
}

pub mod entity {
    pub use chorus_entity::*;
}

pub mod item {
    pub use chorus_item::*;
}

pub mod math {
    pub use chorus_math::*;
}

pub mod interaction {
    pub use chorus_interaction::*;
}

pub mod movement {
    pub use chorus_movement::*;
}

pub mod worldgen {
    pub use chorus_worldgen::*;
}

pub mod level {
    pub use chorus_level::*;
}

use core::config::Config;
use core::schedule::*;
use logger::setup_logger;
use server::Server;

#[derive(bevy_ecs::prelude::Resource, Default)]
pub struct ShutdownState {
    pub done: bool,
}

pub fn shutdown(world: &mut bevy_ecs::prelude::World) {
    let already = world.get_resource::<ShutdownState>().map(|state| state.done).unwrap_or(false);
    if already {
        return;
    }
    if let Some(mut state) = world.get_resource_mut::<ShutdownState>() {
        state.done = true;
    } else {
        world.insert_resource(ShutdownState { done: true });
    }

    let _tag = tracing::info_span!("shutdown").entered();
    let compact = world.get_resource::<LevelConfig>().is_some_and(|level| level.database.shutdown_compaction);
    if let Some(saved) = save::save_world(world, save::SaveMode::Blocking) {
        info!("saved {saved} chunks before exiting");
        if compact && let Some(storage) = world.resource::<level::Level>().storage() {
            info!("compacting the level database before exiting");
            if let Err(err) = storage.compact_blocking() {
                warn!("failed to compact the level database: {err}");
            }
        }
    }
    logger::flush();
    console::shutdown();
}

pub struct ShutdownPlugin;

impl Plugin for ShutdownPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(bevy_app::Last, save_on_exit);
    }
}

fn save_on_exit(mut exits: bevy_ecs::prelude::MessageReader<AppExit>, mut commands: bevy_ecs::prelude::Commands) {
    if exits.read().next().is_some() {
        commands.queue(|world: &mut bevy_ecs::prelude::World| shutdown(world));
    }
}

#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug, Default)]
pub struct Embedded;

#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedulerAuthority {
    LoopRunner,
    Driver,
}

#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug)]
pub struct SchedulerControl {
    pub authority: SchedulerAuthority,
}

pub struct LoopRunner;

impl LoopRunner {
    pub fn run(mut app: App) -> AppExit {
        let plugins_state = app.plugins_state();
        if plugins_state != PluginsState::Cleaned {
            while app.plugins_state() == PluginsState::Adding {
                bevy_tasks::tick_global_task_pools_on_main_thread();
            }
            app.finish();
            app.cleanup();
        }

        let external_scheduler = app
            .world()
            .get_resource::<SchedulerControl>()
            .map(|control| control.authority == SchedulerAuthority::Driver)
            .unwrap_or(false);

        loop {
            app.update();

            if let Some(exit) = app.should_exit() {
                shutdown(app.world_mut());
                return exit;
            }

            let gap_started = Instant::now();
            let deadline = gap_started + app.world().resource::<TickClock>().remaining();
            let mut slept = Duration::ZERO;

            if external_scheduler {
                // Task driving is owned by the embedded scheduler driver.
                // Only pace the loop to the tick deadline to avoid busy-waiting.
                let now = Instant::now();
                if now < deadline {
                    spin_sleep::sleep(deadline.saturating_duration_since(now));
                    slept = deadline.saturating_duration_since(gap_started);
                }
            } else {
                loop {
                    run_tasks(app.world_mut(), deadline);
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    match app.world_mut().resource_mut::<Scheduler>().next_wake() {
                        Some(wake) if wake < deadline => std::thread::sleep(wake.saturating_duration_since(now)),
                        _ => spin_sleep::sleep(deadline.saturating_duration_since(now)),
                    }
                    slept += now.elapsed();
                }
            }
            app.world_mut().resource_mut::<Scheduler>().record_gap(gap_started.elapsed(), slept);
        }
    }
}

fn thread_policy(min_threads: usize, max_threads: usize, percent: f32) -> TaskPoolThreadAssignmentPolicy {
    TaskPoolThreadAssignmentPolicy {
        min_threads,
        max_threads,
        percent,
        on_thread_spawn: None,
        on_thread_destroy: None,
    }
}

pub struct ChorusPlugin {
    pub config: Option<Config>,
    pub schedule_driver: bool,
    pub console: bool,
    pub redstone: bool,
    pub features: GameFeatures,
}

#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameFeatures {
    pub combat: bool,
    pub hunger: bool,
    pub mob_spawning: bool,
}

impl Default for GameFeatures {
    fn default() -> Self {
        Self {
            combat: true,
            hunger: true,
            mob_spawning: true,
        }
    }
}

impl GameFeatures {
    pub fn combat(features: Option<bevy_ecs::prelude::Res<Self>>) -> bool {
        features.is_none_or(|features| features.combat)
    }

    pub fn hunger(features: Option<bevy_ecs::prelude::Res<Self>>) -> bool {
        features.is_none_or(|features| features.hunger)
    }

    pub fn mob_spawning(features: Option<bevy_ecs::prelude::Res<Self>>) -> bool {
        features.is_none_or(|features| features.mob_spawning)
    }
}

impl Default for ChorusPlugin {
    fn default() -> Self {
        Self {
            config: None,
            schedule_driver: true,
            console: true,
            redstone: true,
            features: GameFeatures::default(),
        }
    }
}

impl ChorusPlugin {
    pub fn embedded() -> Self {
        Self { console: false, ..Default::default() }
    }

    pub fn headless() -> Self {
        Self {
            schedule_driver: false,
            ..Default::default()
        }
    }

    pub fn with_config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }

    pub fn without_redstone(mut self) -> Self {
        self.redstone = false;
        self
    }

    pub fn with_features(mut self, features: GameFeatures) -> Self {
        self.features = features;
        self
    }
}

impl Plugin for ChorusPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ConfigPlugin { config: self.config.clone() })
            .init_config::<ServerConfig>()
            .init_config::<NetworkConfig>()
            .init_config::<LevelConfig>()
            .init_config::<PackConfig>()
            .init_config::<LogConfig>()
            .init_config::<PermissionConfig>()
            .init_config::<RedstoneConfig>();

        app.init_resource::<ShutdownState>();

        let authority = if self.schedule_driver { SchedulerAuthority::Driver } else { SchedulerAuthority::LoopRunner };
        app.insert_resource(SchedulerControl { authority });

        if self.schedule_driver {
            app.insert_resource(Embedded);
        }

        schedule::configure_phases(app);

        app.init_resource::<TickClock>().init_resource::<Scheduler>().add_systems(RunFixedMainLoop, run_fixed_tick);

        if !app.is_plugin_added::<TaskPoolPlugin>() {
            let threads = app.world().resource::<ServerConfig>().threads.count();
            let every_pool_gets_one = threads >= 3;
            let min_threads = usize::from(every_pool_gets_one);
            let async_limit = if every_pool_gets_one { threads - 2 } else { usize::MAX };
            app.add_plugins(TaskPoolPlugin {
                task_pool_options: TaskPoolOptions {
                    min_total_threads: threads,
                    max_total_threads: threads,
                    io: thread_policy(min_threads, 2, 0.1),
                    async_compute: thread_policy(min_threads, async_limit, 0.75),
                    compute: thread_policy(min_threads, usize::MAX, 1.0),
                },
            });
        }

        app.add_systems(PreStartup, setup_logger).add_plugins((level::LevelPlugin, Server, network::NetworkPlugin));
        app.add_plugins((
            network::handler::PacketHandlers,
            command::CommandPlugin,
            form::FormPlugin,
            world::WorldPlugin,
            actor::ActorPlugin,
            chat::ChatPlugin,
            player::health::HealthPlugin,
            player::fall::FallPlugin,
            player::combat::CombatPlugin,
            player::hunger::HungerPlugin,
            player::food::FoodPlugin,
            player::using::ItemUsePlugin,
            player::potion::PotionPlugin,
            player::effect::EffectPlugin,
            player::wear::WearPlugin,
        ))
        .add_plugins((
            player::shield::ShieldPlugin,
            player::smash::SmashPlugin,
            player::crossbow::CrossbowPlugin,
            player::brush::BrushPlugin,
            player::riptide::RiptidePlugin,
        ))
        .add_plugins(network::network::Network);

        app.insert_resource(self.features);
        if self.redstone {
            app.add_plugins(redstone::RedstonePlugin);
        }

        app.add_plugins(chorus_nethernet::NetherNetPlugin);
        app.add_plugins(server_auth::ServerAuthPlugin);
        app.add_plugins(vanilla::VanillaProtocolPlugin);

        if self.schedule_driver {
            app.add_systems(bevy_app::Last, drive_scheduler);
        }
        // Shutdown handling is shared between headless and embedded runners.
        app.add_plugins(ShutdownPlugin);
        if self.console {
            app.add_plugins(console::ConsolePlugin::default());
        } else {
            app.add_plugins(console::ConsolePlugin::embedded());
        }
    }
}

fn drive_scheduler(world: &mut bevy_ecs::prelude::World) {
    // Only the configured owner drives the scheduler; prevents double run_tasks.
    let owner_is_driver = world.get_resource::<SchedulerControl>().map(|control| control.authority == SchedulerAuthority::Driver).unwrap_or(true);
    if !owner_is_driver {
        return;
    }
    let deadline = Instant::now() + Duration::from_millis(10);
    run_tasks(world, deadline);
}

pub struct Chorus;

impl Chorus {
    pub fn init() -> App {
        let mut app = App::new();
        app.add_plugins(ChorusPlugin::headless()).set_runner(LoopRunner::run);
        app
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::core::config::Config;
    use bevy_ecs::schedule::Schedules;

    fn plugin_variants() -> [(&'static str, ChorusPlugin); 5] {
        let without_gameplay = GameFeatures {
            combat: false,
            hunger: false,
            mob_spawning: false,
        };
        [
            ("default", ChorusPlugin::default()),
            ("embedded", ChorusPlugin::embedded()),
            ("headless", ChorusPlugin::headless()),
            ("headless without redstone", ChorusPlugin::headless().without_redstone()),
            ("headless without gameplay features", ChorusPlugin::headless().with_features(without_gameplay)),
        ]
    }

    fn initialise_every_schedule(plugin: ChorusPlugin) -> App {
        let mut app = App::new();
        app.add_plugins(plugin.with_config(Config::default()));
        app.finish();
        app.cleanup();
        let labels: Vec<_> = app.world().resource::<Schedules>().iter().map(|(_, schedule)| schedule.label()).collect();
        assert!(!labels.is_empty());
        for label in labels {
            app.world_mut().schedule_scope(label, |world, schedule| {
                schedule.initialize(world).unwrap();
            });
        }
        app
    }

    fn schedule_order(variant: &str, app: &App) -> String {
        use std::fmt::Write;
        let mut schedules: Vec<_> = app.world().resource::<Schedules>().iter().map(|(label, schedule)| (format!("{label:?}"), schedule)).collect();
        schedules.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = String::new();
        for (label, schedule) in schedules {
            writeln!(out, "{variant} | {label} | {}", schedule.systems_len()).unwrap();
            let mut names = std::collections::HashMap::new();
            for (key, system) in schedule.systems().unwrap() {
                writeln!(out, "  system {}", system.name()).unwrap();
                names.insert(key, system.name().to_string());
            }
            let mut conflicts: Vec<String> = schedule
                .graph()
                .conflicting_systems()
                .iter()
                .map(|(a, b, _)| {
                    let mut pair = [names[a].clone(), names[b].clone()];
                    pair.sort();
                    format!("  conflict {} <> {}", pair[0], pair[1])
                })
                .collect();
            conflicts.sort();
            for conflict in conflicts {
                writeln!(out, "{conflict}").unwrap();
            }
        }
        out
    }

    #[test]
    fn dump_schedule_order_when_requested() {
        let Some(path) = std::env::var_os("CHORUS_SCHEDULE_DUMP") else {
            return;
        };
        let mut out = String::new();
        for (name, plugin) in plugin_variants() {
            let app = initialise_every_schedule(plugin);
            out.push_str(&schedule_order(name, &app));
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn every_plugin_variant_initialises_every_schedule_without_a_param_conflict() {
        for (name, plugin) in plugin_variants() {
            let app = initialise_every_schedule(plugin);
            assert!(app.world().resource::<Schedules>().iter().any(|(_, schedule)| schedule.systems_len() > 0), "{name}");
        }
    }

    #[test]
    fn the_tick_runs_the_phases_in_vanilla_order_with_circuits_after_actors() {
        use bevy_ecs::schedule::ScheduleLabel;
        let mut app = App::new();
        app.add_plugins(ChorusPlugin::headless().with_config(Config::default()));
        let expected = [
            schedule::Receive.intern(),
            schedule::Dimensions.intern(),
            schedule::Blocks.intern(),
            schedule::Players.intern(),
            schedule::Actors.intern(),
            redstone::plugin::Circuits.intern(),
            schedule::Finish.intern(),
        ];
        assert_eq!(app.world().resource::<TickOrder>().phases(), expected);
    }
}
