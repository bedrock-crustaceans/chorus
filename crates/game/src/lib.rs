extern crate self as chorus;

pub mod actor;
pub mod block_edit;
pub mod chat;
pub mod command;
pub mod console;
pub mod debug;
pub mod dialogue;
pub mod form;
pub mod format;
pub mod inventory;
mod json;
pub mod network;
pub mod player;
pub mod registry;
pub mod request;
pub mod save;
pub mod server;
pub mod world;

pub use chorus_server::{app, logger, resource, schedule};

pub mod block {
    pub use chorus_block::*;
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

#[cfg(test)]
mod worldgen {
    pub use chorus_worldgen::*;
}

pub mod protocol {
    pub use chorus_network::protocol::*;
}

pub mod level {
    pub use chorus_level::*;
}

use core::schedule::*;
