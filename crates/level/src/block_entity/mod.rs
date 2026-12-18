mod at;
mod codec;
mod component;
mod system;
pub(crate) mod tick;

pub use at::{BlockEntityAt, block_entity_at};
pub use codec::{BlockEntityCodecs, BlockEntityPlugin, BlockEntitySyncPlugin, LoadFunction, SaveFunction, Stored};
pub use component::{BlockEntities, BlockEntity, BlockEntityIndex, BlockEntityOf, ClientNbt, Destroyed, DropsWithheld, Idle, KeptNbt};
pub(crate) use system::stored_on_despawn;
pub use system::{
    BlockEntitySystems, StoredBlockEntities, attach_block_entity, block_entities_of, detach_block_entity, reconcile_block_entities, refresh_block_entities, restore_block_entity,
    stored_block_entities, stored_nbt, stored_nbt_as, track_block_entity_chunks,
};
pub use tick::{BlockEntityTickFunction, BlockEntityTickPlugin};

#[cfg(test)]
mod tests;
