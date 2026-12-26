use super::{InteractionRules, target_bounds, view_direction};
use crate::actor::history::BodyHistory;
use crate::actor::physics::Physics;
use crate::entity::components::transform::Transform;
use crate::interaction::{AttackContext, AttackReject, aim_miss, validate_attack};
use crate::level::DimensionId;
use crate::math::Aabb;
use crate::network::session::SessionLatency;
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::movement::AuthoritativeMovement;
use crate::player::server_auth::ServerAuthConfig;
use crate::server::ServerState;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use std::fmt;
use std::time::Duration;

/// How well an attack was aimed at the target where the attacker saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackAim {
    /// The target's box at the time it was seen.
    pub target_bounds: Aabb,
    /// Blocks between the view ray and the box, 0 when the ray hits it.
    pub miss: f32,
    /// Blocks from the attacker's eye to the box.
    pub distance: f32,
    /// Blocks from the attacker's eye to the target's box now.
    pub current_distance: f32,
    pub rewind_ticks: u32,
    pub round_trip: Option<Duration>,
}

impl fmt::Display for AttackAim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "distance={:.2} current_distance={:.2} miss={:.2} rewind={} round_trip={:?}",
            self.distance, self.current_distance, self.miss, self.rewind_ticks, self.round_trip
        )
    }
}

pub(super) type AimAttacker = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static AuthoritativeMovement,
    Option<&'static SessionLatency>,
);
pub(super) type AimTarget = (
    &'static Transform,
    &'static DimensionId,
    Option<&'static AuthoritativeMovement>,
    Option<&'static Physics>,
    Option<&'static BodyHistory>,
);

#[derive(SystemParam)]
pub(super) struct AimParams<'w, 's> {
    pub rules: Res<'w, InteractionRules>,
    config: Res<'w, ServerAuthConfig>,
    state: Res<'w, ServerState>,
    pub attackers: Query<'w, 's, AimAttacker, With<Player>>,
    pub targets: Query<'w, 's, AimTarget>,
}

impl AimParams<'_, '_> {
    /// Judges the attack against each position the attacker may have seen and keeps the best one.
    pub fn judge(&self, attacker: Entity, target: Entity, click_position: Vec3) -> Option<(AttackAim, Result<(), AttackReject>)> {
        let (transform, _, gamemode, movement, latency) = self.attackers.get(attacker).ok()?;
        let (target_transform, dimension, target_movement, physics, history) = self.targets.get(target).ok()?;
        let current = target_bounds(target_transform, target_movement, physics)?;
        let rules = self.config.attack_rules(self.rules.attack);
        let round_trip = latency.and_then(|latency| latency.round_trip);
        let last_recorded = self.state.tick() - 1;

        let judge = |rewind_ticks: u32, bounds: Aabb| {
            let context = AttackContext {
                player_position: transform.position,
                camera: transform.position,
                view_direction: view_direction(movement.interact_rotation.unwrap_or(transform.rotation)),
                click_position,
                creative: *gamemode == Gamemode::Creative,
                target_position: target_transform.position + bounds.feet() - current.feet(),
                target_bounds: bounds,
                target_hitboxes: &[],
                target_pick_radius: 0.0,
            };
            let aim = AttackAim {
                target_bounds: bounds,
                miss: aim_miss(&rules, &context),
                distance: bounds.distance_to(transform.position),
                current_distance: current.distance_to(transform.position),
                rewind_ticks,
                round_trip,
            };
            (aim, validate_attack(&rules, &context))
        };

        self.rules
            .rewind
            .ages(round_trip, self.config.max_rewind_ticks)
            .filter_map(|age| match age {
                0 => Some((0, current)),
                _ => history?.at(last_recorded - i64::from(age), *dimension).map(|bounds| (age, bounds)),
            })
            .map(|(age, bounds)| judge(age, bounds))
            .min_by(|(a, a_verdict), (b, b_verdict)| {
                let order = a_verdict.is_err().cmp(&b_verdict.is_err());
                order.then(a.miss.total_cmp(&b.miss)).then(a.distance.total_cmp(&b.distance))
            })
            .or_else(|| Some(judge(0, current)))
    }
}
