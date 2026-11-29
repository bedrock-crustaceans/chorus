use crate::Tick;
use crate::actor::physics::BlockCollision;
use crate::block::block_id;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSet, DamageSource, Dead};
use crate::player::movement::Locomotion;
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport, Player};
use crate::registry::block_registry::BlockRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, Entity, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec3};

pub const SAFE_FALL_DISTANCE: f32 = 3.0;

const PLAYER_HALF_WIDTH: f32 = 0.3;
const GROUND_TOLERANCE: f32 = 0.05;
const CUSHIONING_BLOCKS: [&str; 4] = [block_id::WATER, block_id::FLOWING_WATER, block_id::LADDER, block_id::VINE];

pub fn fall_damage(distance: f32) -> f32 {
    fall_damage_with(distance, 0.0)
}

pub fn fall_damage_with(distance: f32, forgiveness: f32) -> f32 {
    let safe = SAFE_FALL_DISTANCE + forgiveness;
    if distance.is_finite() && distance > safe { (distance - safe).ceil() } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    Airborne,
    Grounded,
    Cushioned,
}

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct FallTracker {
    distance: f32,
    last_feet_y: Option<f32>,
}

impl FallTracker {
    pub fn distance(&self) -> f32 {
        self.distance
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update(&mut self, feet_y: f32, footing: Footing) -> f32 {
        self.update_with(feet_y, footing, 0.0)
    }

    pub fn update_with(&mut self, feet_y: f32, footing: Footing, forgiveness: f32) -> f32 {
        if let Some(previous) = self.last_feet_y.replace(feet_y) {
            self.distance = (self.distance + previous - feet_y).max(0.0);
        }
        match footing {
            Footing::Airborne => 0.0,
            Footing::Grounded => fall_damage_with(std::mem::take(&mut self.distance), forgiveness),
            Footing::Cushioned => {
                self.distance = 0.0;
                0.0
            }
        }
    }
}

pub fn is_standing(level: &Level, blocks: &BlockRegistry, dimension: i32, eye: Vec3) -> bool {
    let collision = BlockCollision {
        level,
        blocks,
        dimension,
        air: blocks.get_block_id("minecraft:air"),
    };
    is_supported(&collision, eye - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0))
}

pub struct FallPlugin;

impl Plugin for FallPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Tick, track_falls.in_set(DamageSet::Request));
    }
}

fn is_cushioning(collision: &BlockCollision, block: IVec3) -> bool {
    collision
        .level
        .get_block(collision.dimension, block.x, block.y, block.z, 0)
        .and_then(|id| collision.blocks.get_permutation(id))
        .is_some_and(|permutation| CUSHIONING_BLOCKS.contains(&permutation.get_identifier()))
}

fn is_supported(collision: &BlockCollision, feet: Vec3) -> bool {
    let (min_x, max_x) = ((feet.x - PLAYER_HALF_WIDTH).floor() as i32, (feet.x + PLAYER_HALF_WIDTH).floor() as i32);
    let (min_z, max_z) = ((feet.z - PLAYER_HALF_WIDTH).floor() as i32, (feet.z + PLAYER_HALF_WIDTH).floor() as i32);
    let below = (feet.y - GROUND_TOLERANCE).floor() as i32;

    (min_x..=max_x).any(|x| {
        (min_z..=max_z).any(|z| {
            (below - 1..=below).any(|y| {
                collision.collision_box(IVec3::new(x, y, z)).is_some_and(|(box_min, box_max)| {
                    box_min.x < feet.x + PLAYER_HALF_WIDTH
                        && box_max.x > feet.x - PLAYER_HALF_WIDTH
                        && box_min.z < feet.z + PLAYER_HALF_WIDTH
                        && box_max.z > feet.z - PLAYER_HALF_WIDTH
                        && box_max.y >= feet.y - GROUND_TOLERANCE
                        && box_min.y <= feet.y + GROUND_TOLERANCE
                })
            })
        })
    })
}

fn is_cushioned(collision: &BlockCollision, feet: Vec3) -> bool {
    let (x, z) = (feet.x.floor() as i32, feet.z.floor() as i32);
    [feet.y.floor() as i32, (feet.y + 1.0).floor() as i32]
        .into_iter()
        .any(|y| is_cushioning(collision, IVec3::new(x, y, z)))
}

fn resolve_footing(cushioned: bool, grounded: bool) -> Footing {
    if cushioned {
        Footing::Cushioned
    } else if grounded {
        Footing::Grounded
    } else {
        Footing::Airborne
    }
}

type Falling = (
    Entity,
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PendingTeleport,
    &'static mut FallTracker,
    &'static Effects,
    &'static Locomotion,
);

pub fn track_falls(level: Res<Level>, blocks: Res<BlockRegistry>, mut players: Query<Falling, (With<Player>, Without<Dead>)>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>) {
    let air = blocks.get_block_id("minecraft:air");
    for (entity, transform, dimension, gamemode, pending, mut tracker, effects, locomotion) in &mut players {
        if pending.is_pending() || gamemode.invulnerable() {
            tracker.reset();
            continue;
        }

        let feet = transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: dimension.0,
            air,
        };
        let footing = resolve_footing(is_cushioned(&collision, feet), locomotion.grounded);
        let damage = tracker.update_with(feet.y, footing, effects.fall_forgiveness());
        if damage > 0.0 {
            requests.write(DamageRequest {
                id: ids.allocate(),
                entity,
                amount: damage,
                source: DamageSource::Fall,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_is_the_distance_past_three_blocks_rounded_up() {
        assert_eq!(fall_damage(0.0), 0.0);
        assert_eq!(fall_damage(3.0), 0.0);
        assert_eq!(fall_damage(3.1), 1.0);
        assert_eq!(fall_damage(4.0), 1.0);
        assert_eq!(fall_damage(6.0), 3.0);
        assert_eq!(fall_damage(23.0), 20.0);
        assert_eq!(fall_damage(f32::NAN), 0.0);
        assert_eq!(fall_damage(f32::INFINITY), 0.0);
    }

    #[test]
    fn forgiveness_extends_the_safe_distance_and_slow_falling_removes_damage() {
        assert_eq!(fall_damage_with(6.0, 0.0), 3.0);
        assert_eq!(fall_damage_with(6.0, 2.0), 1.0);
        assert_eq!(fall_damage_with(5.0, 2.0), 0.0);
        assert_eq!(fall_damage_with(200.0, f32::INFINITY), 0.0);

        let mut tracker = FallTracker::default();
        tracker.update_with(20.0, Footing::Airborne, 3.0);
        assert_eq!(tracker.update_with(10.0, Footing::Grounded, 3.0), 4.0);
    }

    #[test]
    fn landing_deals_damage_for_the_whole_drop() {
        let mut tracker = FallTracker::default();
        assert_eq!(tracker.update(10.0, Footing::Airborne), 0.0);
        assert_eq!(tracker.update(8.0, Footing::Airborne), 0.0);
        assert_eq!(tracker.update(4.0, Footing::Grounded), 3.0);
        assert_eq!(tracker.distance(), 0.0);
        assert_eq!(tracker.update(4.0, Footing::Grounded), 0.0);
    }

    #[test]
    fn jumping_and_short_drops_are_safe() {
        let mut tracker = FallTracker::default();
        tracker.update(4.0, Footing::Grounded);
        tracker.update(5.2, Footing::Airborne);
        assert_eq!(tracker.update(4.0, Footing::Grounded), 0.0);
        tracker.update(7.0, Footing::Airborne);
        assert_eq!(tracker.update(4.0, Footing::Grounded), 0.0);
    }

    #[test]
    fn rising_cancels_earlier_fall_distance() {
        let mut tracker = FallTracker::default();
        tracker.update(20.0, Footing::Airborne);
        tracker.update(15.0, Footing::Airborne);
        tracker.update(19.0, Footing::Airborne);
        assert_eq!(tracker.distance(), 1.0);
    }

    #[test]
    fn cushioned_landings_and_resets_forgive_the_fall() {
        let mut tracker = FallTracker::default();
        tracker.update(30.0, Footing::Airborne);
        assert_eq!(tracker.update(10.0, Footing::Cushioned), 0.0);
        assert_eq!(tracker.update(10.0, Footing::Grounded), 0.0);

        tracker.update(30.0, Footing::Airborne);
        tracker.reset();
        assert_eq!(tracker.update(10.0, Footing::Grounded), 0.0);
    }

    #[test]
    fn the_ground_flag_decides_the_footing_unless_cushioned() {
        assert_eq!(resolve_footing(false, true), Footing::Grounded);
        assert_eq!(resolve_footing(false, false), Footing::Airborne);
        assert_eq!(resolve_footing(true, false), Footing::Cushioned);
        assert_eq!(resolve_footing(true, true), Footing::Cushioned);
    }

    #[test]
    fn creative_and_spectator_take_no_fall_damage() {
        use crate::player::health::{DamageOutcome, Health};
        for gamemode in [Gamemode::Creative, Gamemode::Spectator] {
            assert_eq!(Health::default().apply(DamageSource::Fall, fall_damage(30.0), gamemode), DamageOutcome::Ignored);
        }
    }
}
