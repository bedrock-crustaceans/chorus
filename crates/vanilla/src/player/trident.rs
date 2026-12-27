use crate::actor::projectile::ProjectileSystems;
use crate::actor::retrieval::{pick_up_retrievables, return_to_owner};
use crate::actor::targeting::ask_targets;
use crate::player::riptide::{reach_of_spins, start_spin, tick_spin};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoSystem;
use bevy_ecs::schedule::IntoScheduleConfigs;

pub struct TridentPlugin;

impl Plugin for TridentPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            crate::schedule::Actors,
            (return_to_owner.before(ProjectileSystems), pick_up_retrievables.after(ProjectileSystems)).in_set(crate::schedule::ActorStage::Tick),
        )
        .add_systems(
            crate::schedule::Players,
            (start_spin, reach_of_spins.pipe(ask_targets), tick_spin)
                .chain()
                .in_set(crate::schedule::PlayerStage::Move)
                .before(crate::player::movement::MovementStage::Simulate),
        );
    }
}
