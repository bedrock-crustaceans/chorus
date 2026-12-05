use crate::actor::projectile::ProjectileSystems;
use crate::actor::retrieval::{pick_up_retrievables, return_to_owner};
use crate::player::riptide::{start_spin, tick_spin};
use bevy_app::{App, Plugin};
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
            (start_spin, tick_spin)
                .chain()
                .in_set(crate::schedule::PlayerStage::Move)
                .before(crate::player::movement::MovementStage::Simulate),
        );
    }
}
