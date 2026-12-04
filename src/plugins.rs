use crate::ShutdownPlugin;
use crate::actor::ActorPlugin;
use crate::actor::firework::FireworkPlugin;
use crate::actor::fishing::FishingPlugin;
use crate::actor::projectile::ProjectilePlugin;
use crate::actor::retrieval::RetrievalPlugin;
use crate::actor::spawning::MobSpawningPlugin;
use crate::app::{RunnerPlugin, TaskPoolsPlugin};
use crate::chat::ChatPlugin;
use crate::command::CommandPlugin;
use crate::console::ConsolePlugin;
use crate::core::config::ConfigPlugin;
use crate::core::schedule::SchedulerPlugin;
use crate::debug::DebugPlugin;
use crate::form::FormPlugin;
use crate::level::LevelPlugin;
use crate::logger::LogPlugin;
use crate::network::NetworkPlugin;
use crate::network::handler::PacketHandlers;
use crate::network::network::Network;
use crate::player::brush::BrushPlugin;
use crate::player::combat::CombatPlugin;
use crate::player::crossbow::CrossbowPlugin;
use crate::player::effect::EffectPlugin;
use crate::player::fall::FallPlugin;
use crate::player::food::FoodPlugin;
use crate::player::health::HealthPlugin;
use crate::player::hunger::HungerPlugin;
use crate::player::potion::PotionPlugin;
use crate::player::riptide::RiptidePlugin;
use crate::player::shield::ShieldPlugin;
use crate::player::smash::SmashPlugin;
use crate::player::using::ItemUsePlugin;
use crate::player::wear::WearPlugin;
use crate::redstone::RedstonePlugin;
use crate::registry::Registry;
use crate::schedule::TickPlugin;
use crate::server::Server;
use crate::server::profile::ProfilePlugin;
use crate::server_auth::ServerAuthPlugin;
use crate::server_auth::interaction::InteractionPlugin;
use crate::server_auth::inventory::InventoryPlugin;
use crate::server_auth::movement::MovementPlugin;
use crate::vanilla::VanillaProtocolPlugin;
use crate::world::WorldPlugin;
use crate::world::bed::BedPlugin;
use crate::world::behavior::BlockBehaviorPlugin;
use crate::world::block_entity::BlockEntityPlugin;
use crate::world::bucket::BucketPlugin;
use crate::world::container::ContainerPlugin;
use crate::world::fluid::FluidPlugin;
use crate::world::furnace::FurnacePlugin;
use crate::world::jukebox::JukeboxPlugin;
use crate::world::structure::StructurePlugin;
use crate::world::tnt::TntPlugin;
use crate::world::window::WindowPlugin;
use crate::world::workbench::WorkbenchPlugin;
use bevy_app::{PluginGroup, PluginGroupBuilder};
use chorus_nethernet::NetherNetPlugin;

/// Config, tick, scheduler, task pools and the runner. For tests and tools that need the tick without a server.
pub struct MinimalPlugins;

impl PluginGroup for MinimalPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ConfigPlugin::default())
            .add(TickPlugin)
            .add(SchedulerPlugin)
            .add(TaskPoolsPlugin)
            .add(RunnerPlugin::default())
    }
}

/// [`MinimalPlugins`] plus everything a game server needs without vanilla gameplay: network and transport, login,
/// level, chunks, players, actors, chat, commands, forms, inventory, block edits, damage, effects, item use,
/// projectiles, authoritative movement and interaction, protocol output, shutdown and console.
///
/// Some members still hold vanilla parts until they are split: `WorldPlugin` (time, weather), `ActorPlugin`
/// (mob AI and attacks), `ProjectilePlugin` and `EffectPlugin` (vanilla definitions), `Registry` (vanilla
/// generators) and `VanillaProtocolPlugin` (packets for every feature).
pub struct ServerPlugins;

impl PluginGroup for ServerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add_group(MinimalPlugins)
            .add(LogPlugin)
            .add(LevelPlugin)
            .add(Server)
            .add(Registry)
            .add(ProfilePlugin)
            .add(DebugPlugin)
            .add(NetworkPlugin)
            .add(PacketHandlers)
            .add(CommandPlugin)
            .add(FormPlugin)
            .add(BlockBehaviorPlugin)
            .add(BlockEntityPlugin)
            .add(ContainerPlugin)
            .add(WindowPlugin)
            .add(WorldPlugin)
            .add(ProjectilePlugin)
            .add(ActorPlugin)
            .add(ChatPlugin::default())
            .add(HealthPlugin)
            .add(ItemUsePlugin)
            .add(EffectPlugin)
            .add(Network)
            .add(NetherNetPlugin)
            .add(ServerAuthPlugin)
            .add(MovementPlugin)
            .add(InteractionPlugin)
            .add(InventoryPlugin)
            .add(VanillaProtocolPlugin)
            .add(ShutdownPlugin)
            .add(ConsolePlugin::default())
    }
}

/// Vanilla content (blocks, items, actor kinds, loot, recipes, generators). Empty for now: the content is still
/// registered by members of [`ServerPlugins`] and moves here when it gets its own plugins.
pub struct VanillaContentPlugins;

impl PluginGroup for VanillaContentPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
    }
}

/// Vanilla survival mechanics. Disable a member to drop a mechanic; game rules stay the runtime switches.
pub struct VanillaGameplayPlugins;

impl PluginGroup for VanillaGameplayPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(BedPlugin)
            .add(BucketPlugin)
            .add(FluidPlugin)
            .add(WorkbenchPlugin)
            .add(FurnacePlugin)
            .add(TntPlugin)
            .add(JukeboxPlugin)
            .add(StructurePlugin)
            .add(FishingPlugin)
            .add(RetrievalPlugin)
            .add(FireworkPlugin)
            .add(MobSpawningPlugin)
            .add(FallPlugin)
            .add(CombatPlugin)
            .add(HungerPlugin)
            .add(FoodPlugin)
            .add(PotionPlugin)
            .add(WearPlugin)
            .add(ShieldPlugin)
            .add(SmashPlugin)
            .add(CrossbowPlugin)
            .add(BrushPlugin)
            .add(RiptidePlugin)
            .add(RedstonePlugin)
    }
}

/// [`VanillaContentPlugins`] and [`VanillaGameplayPlugins`].
pub struct VanillaPlugins;

impl PluginGroup for VanillaPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add_group(VanillaContentPlugins).add_group(VanillaGameplayPlugins)
    }
}

/// [`ServerPlugins`] and [`VanillaPlugins`]: a vanilla survival server, as the `chorus` binary runs it.
///
/// The members are interleaved in the order the server has always built them, so systems that are not ordered
/// against each other keep their relative order.
pub struct DefaultPlugins;

impl PluginGroup for DefaultPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ConfigPlugin::default())
            .add(TickPlugin)
            .add(SchedulerPlugin)
            .add(TaskPoolsPlugin)
            .add(LogPlugin)
            .add(LevelPlugin)
            .add(Server)
            .add(Registry)
            .add(ProfilePlugin)
            .add(DebugPlugin)
            .add(NetworkPlugin)
            .add(PacketHandlers)
            .add(CommandPlugin)
            .add(FormPlugin)
            .add(BlockBehaviorPlugin)
            .add(BlockEntityPlugin)
            .add(ContainerPlugin)
            .add(BedPlugin)
            .add(BucketPlugin)
            .add(FluidPlugin)
            .add(WorkbenchPlugin)
            .add(WindowPlugin)
            .add(FurnacePlugin)
            .add(TntPlugin)
            .add(JukeboxPlugin)
            .add(StructurePlugin)
            .add(WorldPlugin)
            .add(ProjectilePlugin)
            .add(FishingPlugin)
            .add(RetrievalPlugin)
            .add(FireworkPlugin)
            .add(ActorPlugin)
            .add(MobSpawningPlugin)
            .add(ChatPlugin::default())
            .add(HealthPlugin)
            .add(FallPlugin)
            .add(CombatPlugin)
            .add(HungerPlugin)
            .add(FoodPlugin)
            .add(ItemUsePlugin)
            .add(PotionPlugin)
            .add(EffectPlugin)
            .add(WearPlugin)
            .add(ShieldPlugin)
            .add(SmashPlugin)
            .add(CrossbowPlugin)
            .add(BrushPlugin)
            .add(RiptidePlugin)
            .add(Network)
            .add(RedstonePlugin)
            .add(NetherNetPlugin)
            .add(ServerAuthPlugin)
            .add(MovementPlugin)
            .add(InteractionPlugin)
            .add(InventoryPlugin)
            .add(VanillaProtocolPlugin)
            .add(RunnerPlugin::default())
            .add(ShutdownPlugin)
            .add(ConsolePlugin::default())
    }
}
