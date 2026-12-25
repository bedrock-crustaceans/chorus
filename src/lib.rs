extern crate self as chorus;

use crate::core::config::LevelConfig;
use bevy_app::{App, AppExit, Plugin};
use tracing::{info, warn};

pub mod plugins;
pub mod prelude;
#[cfg(test)]
mod testing;

pub use chorus_game::{block_edit, chat, command, console, debug, dialogue, form, format, inventory, network, request, save, server};
pub use chorus_game::{chained, constraints, overloads, values};
pub use chorus_redstone as redstone;
pub use chorus_server::{app, logger, resource, schedule};
pub use chorus_vanilla::{actor, loot, player, registry, world};

pub mod block {
    pub use chorus_block::*;
    pub use chorus_vanilla_data::blocks as r#impl;
    pub use chorus_vanilla_data::{BLOCK_DEFINITIONS, VanillaBlocks, permutation_tables, survival};

    pub mod block_id {
        pub use chorus_block::block_id::*;
        pub use chorus_vanilla_data::block_id::*;
    }
}

pub mod core {
    pub use chorus_core::*;
}

pub mod entity {
    pub use chorus_actor::*;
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

pub mod protocol {
    pub use bedrock::protocol::*;
    pub use chorus_network::protocol::*;
}

pub mod level {
    pub use chorus_level::*;
}

pub use app::{RunMode, RunnerPlugin, TaskPoolsPlugin};
pub use plugins::{DefaultPlugins, MinimalPlugins, ServerPlugins, VanillaContentPlugins, VanillaGameplayPlugins, VanillaPlugins};

/// Saves the level, players and actors, compacts the database if configured, and flushes the log.
pub fn shutdown(world: &mut bevy_ecs::prelude::World) {
    let _tag = tracing::info_span!("shutdown").entered();
    let compact = world.get_resource::<LevelConfig>().is_some_and(|level| level.database.shutdown_compaction);
    if save::resume_saves(world) {
        info!("resumed held saves before exiting");
    }
    if let Some(saved) = save::save_world(world, save::SaveMode::Blocking) {
        info!("saved {saved} chunks before exiting");
    }
    if let Some(mut open) = world.get_resource_mut::<level::OpenStorages>() {
        for storage in open.iter_mut() {
            if compact {
                info!("compacting {} before exiting", storage.path().display());
                if let Err(err) = storage.compact_blocking() {
                    warn!("failed to compact {}: {err}", storage.path().display());
                }
            }
            if let Err(err) = storage.close() {
                warn!("failed to close {}: {err}", storage.path().display());
            }
        }
    }
    logger::flush();
    console::shutdown();
}

/// Runs [`shutdown`] in `Last` of the update that writes an [`AppExit`], in every [`RunMode`].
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

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::core::config::{Config, ConfigPlugin, ServerConfig, Threads};
    use crate::core::schedule::*;
    use crate::math::BlockPos;
    use bevy_app::{PluginGroup, PluginGroupBuilder};
    use bevy_ecs::schedule::Schedules;

    fn with_default_config(group: impl PluginGroup) -> PluginGroupBuilder {
        group.set(ConfigPlugin { config: Some(Config::default()) })
    }

    fn plugin_variants() -> [(&'static str, PluginGroupBuilder); 5] {
        let defaults = || with_default_config(DefaultPlugins);
        let embedded = RunnerPlugin { mode: RunMode::Embedded };
        [
            ("default", defaults().set(embedded)),
            ("embedded", defaults().set(embedded).set(console::ConsolePlugin { stdin: false })),
            ("headless", defaults()),
            ("headless without redstone", defaults().disable::<redstone::RedstonePlugin>()),
            (
                "headless without gameplay features",
                defaults()
                    .disable::<player::combat::CombatPlugin>()
                    .disable::<player::hunger::HungerPlugin>()
                    .disable::<actor::spawning::MobSpawningPlugin>(),
            ),
        ]
    }

    fn initialise_every_schedule<M>(plugins: impl bevy_app::Plugins<M>) -> App {
        let mut app = App::new();
        app.add_plugins(plugins);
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

    fn ordered_pairs(variant: &str, app: &App) -> String {
        use bevy_ecs::schedule::graph::Direction;
        use bevy_ecs::schedule::{NodeId, SystemKey};
        use std::collections::{BTreeSet, HashMap, HashSet};
        use std::fmt::Write;

        let mut schedules: Vec<_> = app.world().resource::<Schedules>().iter().map(|(label, schedule)| (format!("{label:?}"), schedule)).collect();
        schedules.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = String::new();
        for (label, schedule) in schedules {
            let graph = schedule.graph();
            let names: HashMap<SystemKey, String> = schedule.systems().unwrap().map(|(key, system)| (key, system.name().to_string())).collect();
            let mut occurrences: HashMap<&str, usize> = HashMap::new();
            for name in names.values() {
                *occurrences.entry(name.as_str()).or_default() += 1;
            }
            let hierarchy = graph.hierarchy().graph();
            let dependency = graph.dependency().graph();
            let related = |node: NodeId, direction: Direction| {
                let mut found = vec![node];
                let mut index = 0;
                while index < found.len() {
                    for next in hierarchy.neighbors_directed(found[index], direction) {
                        if !found.contains(&next) {
                            found.push(next);
                        }
                    }
                    index += 1;
                }
                found
            };
            let mut pairs = BTreeSet::new();
            for (&start, name) in &names {
                if occurrences[name.as_str()] > 1 {
                    continue;
                }
                let mut reached = HashSet::new();
                let mut stack: Vec<NodeId> = related(NodeId::System(start), Direction::Incoming)
                    .into_iter()
                    .flat_map(|node| dependency.neighbors(node).collect::<Vec<_>>())
                    .collect();
                while let Some(node) = stack.pop() {
                    for member in related(node, Direction::Outgoing) {
                        if !reached.insert(member) {
                            continue;
                        }
                        match member {
                            NodeId::System(_) => {
                                for owner in related(member, Direction::Incoming) {
                                    stack.extend(dependency.neighbors(owner));
                                }
                            }
                            NodeId::Set(_) => stack.extend(dependency.neighbors(member)),
                        }
                    }
                }
                for node in reached {
                    let NodeId::System(key) = node else { continue };
                    if let Some(other) = names.get(&key).filter(|other| occurrences[other.as_str()] == 1) {
                        pairs.insert(format!("{variant} | {label} | {name} < {other}"));
                    }
                }
            }
            for (a, b, ids) in graph.conflicting_systems().iter() {
                let mut pair = [names[a].as_str(), names[b].as_str()];
                pair.sort();
                let access: Vec<String> = ids.iter().filter_map(|id| app.world().components().get_info(*id)).map(|info| info.name().to_string()).collect();
                pairs.insert(format!("{variant} | {label} | {} <> {} : {}", pair[0], pair[1], access.join(", ")));
            }
            for pair in pairs {
                writeln!(out, "{pair}").unwrap();
            }
        }
        out
    }

    fn systems_per_schedule(app: &App) -> std::collections::BTreeMap<String, Vec<String>> {
        app.world()
            .resource::<Schedules>()
            .iter()
            .map(|(label, schedule)| {
                let mut names: Vec<String> = schedule.systems().unwrap().map(|(_, system)| system.name().to_string()).collect();
                names.sort();
                (format!("{label:?}"), names)
            })
            .collect()
    }

    #[test]
    fn dump_schedule_order_when_requested() {
        let Some(path) = std::env::var_os("CHORUS_SCHEDULE_DUMP") else {
            return;
        };
        let pairs_path = std::env::var_os("CHORUS_SCHEDULE_PAIRS");
        let (mut out, mut pairs) = (String::new(), String::new());
        for (name, group) in plugin_variants() {
            let app = initialise_every_schedule(group);
            out.push_str(&schedule_order(name, &app));
            if pairs_path.is_some() {
                pairs.push_str(&ordered_pairs(name, &app));
            }
        }
        std::fs::write(path, out).unwrap();
        if let Some(pairs_path) = pairs_path {
            std::fs::write(pairs_path, pairs).unwrap();
        }
    }

    fn player_components(plugins: PluginGroupBuilder) -> Vec<String> {
        let mut app = App::new();
        app.add_plugins(plugins);
        app.finish();
        app.cleanup();
        let player = app.world_mut().spawn(player::Player).id();
        let mut names: Vec<String> = app.world().inspect_entity(player).unwrap().map(|(_, info)| info.name().to_string()).collect();
        names.sort();
        names
    }

    const DEFAULT_PLAYER_COMPONENTS: [&str; 38] = [
        "chorus_core::dimension::DimensionId",
        "chorus_game::actor::history::BodyHistory",
        "chorus_game::actor::locomotion::ArmorKnockbackResistance",
        "chorus_game::block_edit::breaking::BlockBreaking",
        "chorus_game::debug::hud::DebugHud",
        "chorus_game::dialogue::PendingDialogue",
        "chorus_game::form::PendingForms",
        "chorus_game::inventory::offers::CraftOffers",
        "chorus_game::inventory::slots::PlayerInventory",
        "chorus_game::player::PendingTeleport",
        "chorus_game::player::Player",
        "chorus_game::player::PlayerEmotes",
        "chorus_game::player::PlayerFlags",
        "chorus_game::player::SyncedEquipment",
        "chorus_game::player::SyncedVisibleEffects",
        "chorus_game::player::chunk_view::ChunkView",
        "chorus_game::player::effect::Effects",
        "chorus_game::player::experience::Experience",
        "chorus_game::player::food::Eater",
        "chorus_game::player::gamemode::FlySpeed",
        "chorus_game::player::gamemode::Gamemode",
        "chorus_game::player::health::Health",
        "chorus_game::player::health::HurtTime",
        "chorus_game::player::hunger::Hunger",
        "chorus_game::player::input_lock::InputLocks",
        "chorus_game::player::item_use::using::ItemInUse",
        "chorus_game::player::movement::abilities::MovementAbilities",
        "chorus_game::player::movement::locomotion::Locomotion",
        "chorus_game::player::potion::Drinker",
        "chorus_game::player::recipe_book::RecipeBook",
        "chorus_game::world::chunks::net::ChunkDelivery",
        "chorus_game::world::chunks::net::ClientWorldState",
        "chorus_vanilla::actor::projectile::LaunchCooldowns",
        "chorus_vanilla::player::combat::AttackCooldown",
        "chorus_vanilla::player::elytra::GlideTime",
        "chorus_vanilla::player::fall::FallTracker",
        "chorus_vanilla::player::shield::Shield",
        "chorus_vanilla::world::enchanting::table::ShownOptions",
    ];

    const SURVIVAL_PLAYER_COMPONENTS: [&str; 9] = [
        "chorus_game::actor::locomotion::ArmorKnockbackResistance",
        "chorus_game::player::food::Eater",
        "chorus_game::player::hunger::Hunger",
        "chorus_game::player::potion::Drinker",
        "chorus_vanilla::player::combat::AttackCooldown",
        "chorus_vanilla::player::elytra::GlideTime",
        "chorus_vanilla::player::fall::FallTracker",
        "chorus_vanilla::player::shield::Shield",
        "chorus_vanilla::world::enchanting::table::ShownOptions",
    ];

    #[test]
    fn a_player_under_default_plugins_has_every_player_component() {
        assert_eq!(player_components(with_default_config(DefaultPlugins)), DEFAULT_PLAYER_COMPONENTS);
    }

    #[test]
    fn a_player_under_server_plugins_has_no_survival_component() {
        let expected: Vec<&str> = DEFAULT_PLAYER_COMPONENTS.into_iter().filter(|name| !SURVIVAL_PLAYER_COMPONENTS.contains(name)).collect();
        assert_eq!(player_components(with_default_config(ServerPlugins)), expected);
    }

    #[test]
    fn every_plugin_variant_initialises_every_schedule_without_a_param_conflict() {
        for (name, group) in plugin_variants() {
            let app = initialise_every_schedule(group);
            assert!(app.world().resource::<Schedules>().iter().any(|(_, schedule)| schedule.systems_len() > 0), "{name}");
        }
    }

    #[test]
    fn every_group_initialises_every_schedule_without_a_param_conflict() {
        let _ = initialise_every_schedule(with_default_config(MinimalPlugins));
        let _ = initialise_every_schedule(with_default_config(ServerPlugins));
        let _ = initialise_every_schedule((with_default_config(ServerPlugins), VanillaContentPlugins));
        let _ = initialise_every_schedule((with_default_config(ServerPlugins), VanillaPlugins));
        let _ = initialise_every_schedule(with_default_config(DefaultPlugins));
    }

    #[test]
    fn default_plugins_hold_the_same_systems_as_server_and_vanilla_plugins() {
        let default = initialise_every_schedule(with_default_config(DefaultPlugins));
        let split = initialise_every_schedule((with_default_config(ServerPlugins), VanillaPlugins));
        assert_eq!(systems_per_schedule(&default), systems_per_schedule(&split));
    }

    #[test]
    fn a_created_config_is_accepted_on_the_next_start() {
        let path = std::env::temp_dir().join(format!("chorus_created_config_{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let start = || {
            let config = Config::open(&path).unwrap();
            initialise_every_schedule(DefaultPlugins.build().set(ConfigPlugin { config: Some(config) }))
        };
        start().world().resource::<Config>().create_missing();
        assert!(path.exists());
        let _ = start();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn query_builds_with_minimal_and_server_plugins() {
        use network::query::{QueryConfig, QueryPlugin};
        for group in [with_default_config(MinimalPlugins).add(QueryPlugin), with_default_config(ServerPlugins)] {
            let config = Config::default().with(QueryConfig { enabled: true, port: 0 });
            let app = initialise_every_schedule(group.set(ConfigPlugin { config: Some(config) }));
            assert!(app.world().resource::<QueryConfig>().enabled);
        }
    }

    #[test]
    fn form_builds_with_minimal_and_server_plugins() {
        use crate::protocol::codec::Packet;
        use bedrock::protocol::v662::packets::ServerSettingsRequestPacket;
        for group in [with_default_config(MinimalPlugins).add(form::FormPlugin), with_default_config(ServerPlugins)] {
            let app = initialise_every_schedule(group);
            assert!(app.world().resource::<crate::protocol::routing::PacketRoutes>().is_routed(ServerSettingsRequestPacket::ID));
        }
    }

    #[test]
    fn dialogue_builds_with_minimal_and_server_plugins() {
        use crate::protocol::BedrockProtocol;
        use crate::protocol::codec::Packet;
        use bedrock::protocol::v662::packets::NpcRequestPacket;
        for group in [with_default_config(MinimalPlugins).add(dialogue::DialoguePlugin), with_default_config(ServerPlugins)] {
            let app = initialise_every_schedule(group);
            assert!(app.world().resource::<crate::protocol::routing::PacketRoutes>().is_routed(NpcRequestPacket::<BedrockProtocol>::ID));
        }
    }

    #[test]
    fn locator_bar_builds_with_minimal_and_server_plugins() {
        for group in [with_default_config(MinimalPlugins).add(world::locator::LocatorBarPlugin), with_default_config(ServerPlugins)] {
            let app = initialise_every_schedule(group);
            assert!(app.world().contains_resource::<world::locator::LocatorBar>());
            assert!(app.world().contains_resource::<world::locator::LocatorBarRules>());
        }
    }

    #[test]
    fn vanilla_locator_bar_builds_with_minimal_and_server_plugins() {
        for group in [
            with_default_config(MinimalPlugins).add(world::locator::VanillaLocatorBarPlugin),
            with_default_config(ServerPlugins).add(world::locator::VanillaLocatorBarPlugin),
        ] {
            let app = initialise_every_schedule(group);
            assert!(!app.world().resource::<world::locator::LocatorBarRules>().player_texture_tiers.is_empty());
        }
    }

    macro_rules! each_plugin {
        ($($plugin:ty),* $(,)?) => {
            [$((std::any::type_name::<$plugin>(), (|group: PluginGroupBuilder| group.disable::<$plugin>()) as fn(PluginGroupBuilder) -> PluginGroupBuilder)),*]
        };
    }

    fn default_plugins_one_by_one() -> Vec<(&'static str, fn(PluginGroupBuilder) -> PluginGroupBuilder)> {
        use crate::player::server_auth::ServerAuthPlugin;
        use crate::{actor::*, player::*, world::*};
        each_plugin![
            ConfigPlugin,
            schedule::TickPlugin,
            SchedulerPlugin,
            app::TaskPoolsPlugin,
            app::RunnerPlugin,
            logger::LogPlugin,
            level::LevelPlugin,
            server::Server,
            registry::Registry,
            resource::ResourcePacksPlugin,
            registry::RegistriesPlugin,
            registry::VanillaBlocksPlugin,
            registry::VanillaItemsPlugin,
            registry::item_uses::VanillaItemUsesPlugin,
            actor::vanilla::VanillaActorsPlugin,
            registry::worldgen::VanillaGeneratorsPlugin,
            server::profile::ProfilePlugin,
            debug::DebugPlugin,
            network::NetworkPlugin,
            network::handler::PacketHandlers,
            command::CommandPlugin,
            dialogue::DialoguePlugin,
            form::FormPlugin,
            behavior::BlockBehaviorPlugin,
            inventory::container::ContainerPlugin,
            bed::BedPlugin,
            door::DoorPlugin,
            bucket::BucketPlugin,
            containers::ContainerWindowsPlugin,
            workbench::WorkbenchPlugin,
            inventory::window::WindowPlugin,
            furnace::FurnacePlugin,
            brewing::BrewingPlugin,
            enchanting::EnchantingPlugin,
            anvil::AnvilPlugin,
            tnt::TntPlugin,
            jukebox::JukeboxPlugin,
            cake::CakePlugin,
            lectern::LecternPlugin,
            locator::LocatorBarPlugin,
            locator::VanillaLocatorBarPlugin,
            sign::SignPlugin,
            banner::BannerPlugin,
            scaffolding::ScaffoldingPlugin,
            structure::StructurePlugin,
            WorldPlugin,
            projectile::ProjectilePlugin,
            fishing::FishingPlugin,
            trident::TridentPlugin,
            firework::FireworkPlugin,
            ActorPlugin,
            display::DisplayActorPlugin,
            spawning::MobSpawningPlugin,
            chat::ChatPlugin,
            health::HealthPlugin,
            fall::FallPlugin,
            combat::CombatPlugin,
            hunger::HungerPlugin,
            food::FoodPlugin,
            item_use::using::ItemUsePlugin,
            potion::PotionPlugin,
            effect::EffectPlugin,
            wear::ArmorPlugin,
            shield::ShieldPlugin,
            totem::TotemPlugin,
            smash::MacePlugin,
            crossbow::CrossbowPlugin,
            brush::BrushPlugin,
            network::network::Network,
            redstone::RedstonePlugin,
            chorus_nethernet::NetherNetPlugin,
            network::query::QueryPlugin,
            ServerAuthPlugin,
            crate::player::movement::MovementPlugin,
            crate::player::interaction::InteractionPlugin,
            inventory::InventoryPlugin,
            PlayerPlugin,
            ShutdownPlugin,
            console::ConsolePlugin,
        ]
        .to_vec()
    }

    const REQUIRED_BY_OTHER_PLUGINS: [&str; 1] = ["chorus_core::config::app::ConfigPlugin"];

    #[test]
    fn default_plugins_without_any_one_plugin_initialise_every_schedule_without_a_param_conflict() {
        let mut failed = Vec::new();
        for (name, without) in default_plugins_one_by_one() {
            let group = without(with_default_config(DefaultPlugins));
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| initialise_every_schedule(group))).is_err() {
                failed.push(name);
            }
        }
        assert_eq!(failed, REQUIRED_BY_OTHER_PLUGINS);
    }

    #[test]
    fn the_tick_runs_the_phases_in_vanilla_order_with_circuits_after_actors() {
        use bevy_ecs::schedule::ScheduleLabel;
        let mut app = App::new();
        app.add_plugins(with_default_config(DefaultPlugins));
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

    #[test]
    fn minimal_plugins_hold_the_tick_without_server_plugins() {
        let app = initialise_every_schedule(with_default_config(MinimalPlugins));
        assert!(app.world().contains_resource::<TickClock>());
        assert!(app.world().contains_resource::<Scheduler>());
        assert!(!app.world().contains_resource::<level::DefaultLevel>());
    }

    mod runner {
        use super::*;
        use bevy_ecs::prelude::{In, MessageWriter, Res, ResMut, Resource, World};
        use bevy_tasks::{AsyncComputeTaskPool, Task};
        use std::time::Duration;

        const TICKS_BEFORE_EXIT: u32 = 3;
        const TICK_LIMIT: u32 = 100;

        struct CountedTask;

        #[derive(Resource, Default)]
        struct Counts {
            ticks: u32,
            task_runs: u32,
        }

        #[derive(Resource)]
        struct Background(Task<u32>);

        fn count_task(_: In<Budget>, mut counts: ResMut<Counts>) -> Wake {
            counts.task_runs += 1;
            Wake::Done
        }

        fn tick(mut counts: ResMut<Counts>, mut scheduler: ResMut<Scheduler>, background: Res<Background>, mut exit: MessageWriter<AppExit>) {
            counts.ticks += 1;
            scheduler.wake::<CountedTask>();
            let done = counts.ticks >= TICKS_BEFORE_EXIT && counts.task_runs > 0 && background.0.is_finished();
            if done {
                exit.write(AppExit::Success);
            } else if counts.ticks >= TICK_LIMIT {
                exit.write(AppExit::error());
            }
        }

        fn app_with(threads: usize, mode: RunMode) -> App {
            let config = Config::default().with(ServerConfig {
                threads: Threads::Count(threads),
                ..ServerConfig::default()
            });
            let mut app = App::new();
            app.add_plugins(MinimalPlugins.set(ConfigPlugin { config: Some(config) }).set(RunnerPlugin { mode }));
            app.init_resource::<Counts>().add_systems(schedule::Finish, tick);
            Scheduler::register::<CountedTask, _>(app.world_mut(), Priority::Background, count_task);
            let background = AsyncComputeTaskPool::get().spawn(async { 1 });
            app.insert_resource(Background(background));
            app
        }

        fn counts(world: &World) -> (u32, u32) {
            let counts = world.resource::<Counts>();
            (counts.ticks, counts.task_runs)
        }

        fn run_loop(threads: usize) {
            assert_eq!(app_with(threads, RunMode::Loop).run(), AppExit::Success);
        }

        #[test]
        fn the_loop_runs_ticks_scheduler_tasks_and_pool_tasks_on_one_thread() {
            run_loop(1);
        }

        #[test]
        fn the_loop_runs_ticks_scheduler_tasks_and_pool_tasks_on_many_threads() {
            run_loop(4);
        }

        #[test]
        fn embedded_mode_runs_scheduler_tasks_in_every_update() {
            let mut app = app_with(1, RunMode::Embedded);
            app.world_mut().resource_mut::<TickClock>().interval = Duration::MAX;
            app.finish();
            app.cleanup();
            app.update();
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 1);
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 2);
        }

        #[test]
        fn manual_mode_leaves_scheduler_tasks_to_the_caller() {
            let mut app = app_with(1, RunMode::Manual);
            app.finish();
            app.cleanup();
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 0);
            run_tasks(app.world_mut(), std::time::Instant::now() + Duration::from_secs(1));
            assert_eq!(counts(app.world()).1, 1);
        }
    }

    #[test]
    fn writing_app_exit_saves_the_level_in_the_same_update() {
        use crate::block::VanillaBlocks;
        use crate::level::dimension_type::DimensionType;
        use crate::level::levels;
        use crate::registry::block_registry::BlockRegistry;
        use crate::worldgen::void::VoidGenerator;
        use bevy_ecs::system::RunSystemOnce;

        let directory = std::env::temp_dir().join(format!("chorus_shutdown_save_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut app = App::new();
        app.add_plugins((with_default_config(MinimalPlugins).set(RunnerPlugin { mode: RunMode::Manual }), ShutdownPlugin));
        app.finish();
        app.cleanup();
        app.world_mut().run_system_once(BlockRegistry::init).unwrap();
        let registry = app.world().resource::<BlockRegistry>();
        let (air, stone) = (registry.air(), registry.get_block_id("minecraft:stone").unwrap());
        let (level, _) = level::Level::open(&directory, "test", 0, registry, 1);
        let level = {
            let level = app.world_mut().spawn(level).id();
            app.world_mut().insert_resource(crate::level::DefaultLevel(level));
            level
        };
        app.world_mut().spawn((
            level::Dimension::new(
                DimensionType::Overworld,
                VoidGenerator {
                    biome: 1,
                    air_id: air.raw(),
                    min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                    sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
                },
            ),
            crate::level::InLevel(level),
        ));
        let overworld = |app: &mut App, step: fn(&mut level::Dimension)| {
            let mut dimension = levels::dimension_mut(app.world_mut(), DimensionType::Overworld.into()).expect("overworld dimension not initialised");
            step(&mut dimension);
            dimension.get_chunk(0, 0).is_some()
        };
        overworld(&mut app, |dimension| dimension.request_chunk(0, 0));
        while !overworld(&mut app, |dimension| drop(dimension.tick())) {
            levels::default_storage_mut(app.world_mut())
                .unwrap()
                .drive_requests(std::time::Instant::now() + std::time::Duration::from_millis(1));
        }
        let mut overworld = levels::dimension_mut(app.world_mut(), DimensionType::Overworld.into()).expect("overworld dimension not initialised");
        assert!(overworld.set_block(BlockPos::new(1, 64, 1), 0, stone));
        assert!(levels::unsaved_chunks(app.world_mut()) > 0);

        app.world_mut().write_message(AppExit::Success);
        app.update();

        assert_eq!(levels::unsaved_chunks(app.world_mut()), 0);
        drop(app);
        let registry = BlockRegistry::vanilla();
        let saved = level::storage::LevelStorage::open(&directory, &registry, 1)
            .unwrap()
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0)
            .unwrap()
            .expect("chunk was saved");
        assert_eq!(saved.get_block(1, 64, 1, 0), Some(stone.raw()));
        let _ = std::fs::remove_dir_all(directory);
    }
}
