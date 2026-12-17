use crate::block_entity::{BlockEntityCodecs, BlockEntitySystems, reconcile_block_entities, refresh_block_entities};
use crate::generators::{DimensionGenerators, SeedParser};
use crate::{BlockUpdated, LevelEventRequest, LevelSoundRequest};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use chorus_core::schedule::Finish;

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimensionGenerators>()
            .init_resource::<crate::levels::DimensionIndex>()
            .init_resource::<crate::levels::OpenStorages>()
            .init_resource::<SeedParser>()
            .add_message::<BlockUpdated>()
            .add_message::<LevelEventRequest>()
            .add_message::<LevelSoundRequest>()
            .init_resource::<BlockEntityCodecs>()
            .configure_sets(Finish, (BlockEntitySystems::Reconcile, BlockEntitySystems::Track, BlockEntitySystems::Refresh).chain())
            .add_systems(Finish, reconcile_block_entities.in_set(BlockEntitySystems::Reconcile))
            .add_systems(Finish, refresh_block_entities.in_set(BlockEntitySystems::Refresh));
    }
}
