use crate::ShutdownPlugin;
use crate::actor::ActorPlugin;
use crate::actor::display::DisplayActorPlugin;
use crate::actor::firework::FireworkPlugin;
use crate::actor::fishing::FishingPlugin;
use crate::actor::projectile::ProjectilePlugin;
use crate::actor::spawning::MobSpawningPlugin;
use crate::actor::vanilla::VanillaActorsPlugin;
use crate::app::{RunnerPlugin, TaskPoolsPlugin};
use crate::chat::ChatPlugin;
use crate::command::CommandPlugin;
use crate::console::ConsolePlugin;
use crate::core::config::ConfigPlugin;
use crate::core::schedule::SchedulerPlugin;
use crate::debug::DebugPlugin;
use crate::dialogue::DialoguePlugin;
use crate::form::FormPlugin;
use crate::inventory::InventoryPlugin;
use crate::inventory::container::ContainerPlugin;
use crate::inventory::window::WindowPlugin;
use crate::level::LevelPlugin;
use crate::logger::LogPlugin;
use crate::network::NetworkPlugin;
use crate::network::handler::PacketHandlers;
use crate::network::network::Network;
use crate::network::query::QueryPlugin;
use crate::player::PlayerPlugin;
use crate::player::brush::BrushPlugin;
use crate::player::combat::CombatPlugin;
use crate::player::crossbow::CrossbowPlugin;
use crate::player::effect::EffectPlugin;
use crate::player::fall::FallPlugin;
use crate::player::food::FoodPlugin;
use crate::player::health::HealthPlugin;
use crate::player::hunger::HungerPlugin;
use crate::player::interaction::InteractionPlugin;
use crate::player::item_use::using::ItemUsePlugin;
use crate::player::movement::MovementPlugin;
use crate::player::persistence::PlayerPersistencePlugin;
use crate::player::potion::PotionPlugin;
use crate::player::server_auth::ServerAuthPlugin;
use crate::player::shield::ShieldPlugin;
use crate::player::smash::MacePlugin;
use crate::player::totem::TotemPlugin;
use crate::player::trident::TridentPlugin;
use crate::player::wear::ArmorPlugin;
use crate::redstone::RedstonePlugin;
use crate::registry::item_uses::VanillaItemUsesPlugin;
use crate::registry::worldgen::VanillaGeneratorsPlugin;
use crate::registry::{RegistriesPlugin, Registry, VanillaBlocksPlugin, VanillaItemsPlugin};
use crate::resource::ResourcePacksPlugin;
use crate::schedule::TickPlugin;
use crate::server::Server;
use crate::server::profile::ProfilePlugin;
use crate::world::WorldPlugin;
use crate::world::anvil::AnvilPlugin;
use crate::world::banner::BannerPlugin;
use crate::world::bed::BedPlugin;
use crate::world::behavior::BlockBehaviorPlugin;
use crate::world::brewing::BrewingPlugin;
use crate::world::bucket::BucketPlugin;
use crate::world::cake::CakePlugin;
use crate::world::containers::ContainerWindowsPlugin;
use crate::world::door::DoorPlugin;
use crate::world::enchanting::EnchantingPlugin;
use crate::world::furnace::FurnacePlugin;
use crate::world::jukebox::JukeboxPlugin;
use crate::world::lectern::LecternPlugin;
use crate::world::locator::{LocatorBarPlugin, VanillaLocatorBarPlugin};
use crate::world::scaffolding::ScaffoldingPlugin;
use crate::world::sign::SignPlugin;
use crate::world::skull::SkullPlugin;
use crate::world::structure::StructurePlugin;
use crate::world::tnt::TntPlugin;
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
/// (mob AI and attacks, vanilla fire rules), `ProjectilePlugin` and `EffectPlugin` (vanilla definitions). Without
/// [`VanillaContentPlugins`] new dimensions are void. Each feature plugin registers its own packets.
pub struct ServerPlugins;

impl PluginGroup for ServerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add_group(MinimalPlugins)
            .add(LogPlugin)
            .add(RegistriesPlugin)
            .add(LevelPlugin)
            .add(Server)
            .add(Registry)
            .add(ResourcePacksPlugin)
            .add(ProfilePlugin)
            .add(DebugPlugin)
            .add(NetworkPlugin)
            .add(PacketHandlers)
            .add(CommandPlugin)
            .add(DialoguePlugin)
            .add(FormPlugin)
            .add(BlockBehaviorPlugin)
            .add(ContainerPlugin)
            .add(WindowPlugin)
            .add(WorldPlugin)
            .add(LocatorBarPlugin)
            .add(ProjectilePlugin)
            .add(ActorPlugin)
            .add(DisplayActorPlugin)
            .add(ChatPlugin::default())
            .add(HealthPlugin)
            .add(ItemUsePlugin)
            .add(EffectPlugin)
            .add(Network)
            .add(NetherNetPlugin)
            .add(QueryPlugin)
            .add(ServerAuthPlugin)
            .add(MovementPlugin)
            .add(InteractionPlugin)
            .add(InventoryPlugin)
            .add(PlayerPlugin)
            .add(PlayerPersistencePlugin)
            .add(ShutdownPlugin)
            .add(ConsolePlugin::default())
    }
}

/// Vanilla content: blocks, items, item uses, mob kinds and the world generators. Loot and recipes are still registered by
/// members of [`ServerPlugins`] and move here when they get their own plugins.
pub struct VanillaContentPlugins;

impl PluginGroup for VanillaContentPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(VanillaBlocksPlugin)
            .add(VanillaItemsPlugin)
            .add(VanillaItemUsesPlugin)
            .add(VanillaActorsPlugin)
            .add(VanillaGeneratorsPlugin)
    }
}

/// Vanilla survival mechanics. Disable a member to drop a mechanic; game rules stay the runtime switches.
pub struct VanillaGameplayPlugins;

impl PluginGroup for VanillaGameplayPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(BedPlugin)
            .add(DoorPlugin)
            .add(BucketPlugin)
            .add(ContainerWindowsPlugin)
            .add(WorkbenchPlugin)
            .add(FurnacePlugin)
            .add(BrewingPlugin)
            .add(EnchantingPlugin)
            .add(AnvilPlugin)
            .add(TntPlugin)
            .add(JukeboxPlugin)
            .add(CakePlugin)
            .add(LecternPlugin)
            .add(VanillaLocatorBarPlugin)
            .add(SignPlugin)
            .add(BannerPlugin)
            .add(SkullPlugin)
            .add(ScaffoldingPlugin)
            .add(StructurePlugin)
            .add(FishingPlugin)
            .add(TridentPlugin)
            .add(FireworkPlugin)
            .add(MobSpawningPlugin)
            .add(FallPlugin)
            .add(CombatPlugin)
            .add(HungerPlugin)
            .add(FoodPlugin)
            .add(PotionPlugin)
            .add(ArmorPlugin)
            .add(ShieldPlugin)
            .add(TotemPlugin)
            .add(MacePlugin)
            .add(CrossbowPlugin)
            .add(BrushPlugin)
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
pub struct DefaultPlugins;

impl PluginGroup for DefaultPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add_group(ServerPlugins).add_group(VanillaPlugins)
    }
}
