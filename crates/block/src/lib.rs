pub const BLOCK_DEFINITIONS: &[u8] = include_bytes!("../resources/block_definitions.nbt");

pub mod block_definition;
pub mod block_id;
pub mod block_permutation;
pub mod block_registry;
pub mod block_type;
pub mod block_upgrade;
#[cfg(test)]
mod collision_tests;
pub mod component;
pub mod hash_utils;
pub mod r#impl;
pub mod permutation_tables;
pub mod placement;
pub mod state;
pub mod tick;
