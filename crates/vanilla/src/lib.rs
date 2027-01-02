pub mod loot;

#[cfg(test)]
mod tests;

pub mod actor {
    pub use chorus_game::actor::*;

    pub mod firework;
    pub mod fishing;
    pub mod projectile;
    pub mod retrieval;
    pub mod spawning;
    pub mod vanilla;
}

pub mod player {
    pub use chorus_game::player::*;

    pub mod brush;
    pub mod combat;
    pub mod crossbow;
    pub mod elytra;
    pub mod equip;
    pub mod fall;
    pub mod food;
    pub mod hunger;
    pub mod potion;
    pub mod powder_snow;
    pub mod riptide;
    pub mod shield;
    pub mod smash;
    pub mod totem;
    pub mod trident;
    pub mod wear;
}

pub mod registry {
    pub use chorus_game::registry::*;
    pub use chorus_vanilla_data::{VanillaBlocksPlugin, VanillaItemsPlugin};

    pub mod item_uses;
    pub mod worldgen;
}

pub mod world {
    pub use chorus_game::world::*;

    pub mod anvil;
    pub mod banner;
    pub mod bed;
    pub mod brewing;
    pub mod bucket;
    pub mod cake;
    pub mod containers;
    pub mod door;
    pub mod enchanting;
    pub mod fluid;
    pub mod furnace;
    pub mod jukebox;
    pub mod lectern;
    pub mod locator;
    pub mod scaffolding;
    pub mod sign;
    pub mod skull;
    pub mod structure;
    pub mod tnt;
    pub mod workbench;

    #[cfg(test)]
    mod behavior_tests;
    #[cfg(test)]
    mod fluid_bench;
    #[cfg(test)]
    mod grass_bench;
    #[cfg(test)]
    mod neighbor_bench;
}

use chorus_game::{block, block_edit, chat, core, entity, inventory, item, level, math, movement, network, protocol, schedule, server};
use chorus_worldgen as worldgen;
