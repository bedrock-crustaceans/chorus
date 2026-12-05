pub use chorus_core::schedule::*;

use bevy_app::{App, Plugin, RunFixedMainLoop};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};

/// The fixed-rate tick: the phase schedules in [`TickOrder`], their stage sets and the [`TickClock`] that runs them.
pub struct TickPlugin;

impl Plugin for TickPlugin {
    fn build(&self, app: &mut App) {
        configure_phases(app);
        app.init_resource::<TickClock>().add_systems(RunFixedMainLoop, run_fixed_tick);
    }
}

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

/// Replication steps inside [`DimensionStage::Replicate`], in order: actors leave views, then enter them, then their state is updated.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplicateStage {
    Despawn,
    Spawn,
    Update,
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
    Move,
    Edit,
    Act,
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

/// Systems that encode actor state into packets. Members also join [`ActorStage::Sync`]. Order `.before(SyncSystems)` to change state before it is encoded.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SyncSystems;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncStage {
    Movement,
    State,
    Motion,
}

pub fn configure_phases(app: &mut App) {
    configure_tick(app);
    app.configure_sets(Receive, (ReceiveStage::Start, ReceiveStage::Connect, ReceiveStage::Decode).chain())
        .configure_sets(Receive, chorus_network::NetworkSystems::Route.in_set(ReceiveStage::Start))
        .configure_sets(Dimensions, (DimensionStage::World, DimensionStage::Stream, DimensionStage::Replicate).chain())
        .configure_sets(
            Dimensions,
            (ReplicateStage::Despawn, ReplicateStage::Spawn, ReplicateStage::Update).chain().in_set(DimensionStage::Replicate),
        )
        .configure_sets(Blocks, (BlockStage::Load, BlockStage::Spawn, BlockStage::Tick, BlockStage::Entities, BlockStage::Flag).chain())
        .configure_sets(Players, (PlayerStage::Request, PlayerStage::Move, PlayerStage::Edit, PlayerStage::Act).chain())
        .configure_sets(Actors, (ActorStage::Tick, ActorStage::Sync, ActorStage::Remove).chain())
        .configure_sets(Actors, (SyncStage::Movement, SyncStage::State, SyncStage::Motion).chain().in_set(ActorStage::Sync).in_set(SyncSystems))
        .configure_sets(Finish, (FinishStage::Cleanup, FinishStage::Send, FinishStage::End).chain());
}
