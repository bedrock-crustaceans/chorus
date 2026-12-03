pub use chorus_core::schedule::*;

use bevy_app::App;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReceiveStage {
    Start,
    Connect,
    Decode,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimensionStage {
    World,
    Stream,
    Replicate,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockStage {
    Load,
    Spawn,
    Tick,
    Entities,
    Flag,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerStage {
    Request,
    Edit,
    Act,
    Move,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorStage {
    Tick,
    Sync,
    Remove,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FinishStage {
    Cleanup,
    Send,
    End,
}

pub fn configure_phases(app: &mut App) {
    configure_tick(app);
    app.configure_sets(Receive, (ReceiveStage::Start, ReceiveStage::Connect, ReceiveStage::Decode).chain())
        .configure_sets(Dimensions, (DimensionStage::World, DimensionStage::Stream, DimensionStage::Replicate).chain())
        .configure_sets(Blocks, (BlockStage::Load, BlockStage::Spawn, BlockStage::Tick, BlockStage::Entities, BlockStage::Flag).chain())
        .configure_sets(Players, (PlayerStage::Request, PlayerStage::Edit, PlayerStage::Act, PlayerStage::Move).chain())
        .configure_sets(Actors, (ActorStage::Tick, ActorStage::Sync, ActorStage::Remove).chain())
        .configure_sets(Finish, (FinishStage::Cleanup, FinishStage::Send, FinishStage::End).chain());
}
