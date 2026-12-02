use crate::Tick;
use crate::actor::physics::{BlockCollision, MovingShapes};
use crate::block::component::climbable_component::ClimbableComponent;
use crate::block::component::fall_damage_component::FallDamageComponent;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSet, DamageSource, Dead};
use crate::player::movement::Locomotion;
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport, Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec3};

pub const SAFE_FALL_DISTANCE: f32 = 3.0;
pub const FALL_PROTECTION_TICKS: u32 = 40;

const PLAYER_HALF_WIDTH: f32 = 0.3;
const GROUND_TOLERANCE: f32 = 0.05;

pub fn fall_damage(distance: f32) -> f32 {
    fall_damage_with(distance, 0.0)
}

pub fn fall_damage_with(distance: f32, forgiveness: f32) -> f32 {
    scaled_fall_damage(distance, forgiveness, 1.0)
}

pub fn scaled_fall_damage(distance: f32, forgiveness: f32, multiplier: f32) -> f32 {
    let damage = (distance * multiplier - SAFE_FALL_DISTANCE - forgiveness).trunc();
    if damage.is_finite() && damage > 0.0 { damage } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    Airborne,
    Grounded,
    Cushioned,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FallProtection {
    pub y: f32,
    pub ticks: u32,
}

impl FallProtection {
    pub fn starting_at(y: f32, existing: Option<&Self>) -> Self {
        Self {
            y: existing.map_or(y, |existing| existing.y.min(y)),
            ticks: 0,
        }
    }

    pub fn effective_distance(&self, feet_y: f32, distance: f32) -> f32 {
        if self.y < feet_y { 0.0 } else { (self.y - feet_y).min(distance) }
    }

    pub fn expired(&self, grounded: bool, teleporting: bool) -> bool {
        self.ticks > FALL_PROTECTION_TICKS || grounded || teleporting
    }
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

    pub fn cap_distance(&mut self, limit: f32) {
        self.distance = self.distance.min(limit);
    }

    pub fn update(&mut self, feet_y: f32, footing: Footing) -> f32 {
        self.update_with(feet_y, footing, 0.0)
    }

    pub fn update_with(&mut self, feet_y: f32, footing: Footing, forgiveness: f32) -> f32 {
        self.update_landing(feet_y, footing, forgiveness, 1.0)
    }

    pub fn update_landing(&mut self, feet_y: f32, footing: Footing, forgiveness: f32, multiplier: f32) -> f32 {
        if let Some(previous) = self.last_feet_y.replace(feet_y) {
            self.distance = (self.distance + previous - feet_y).max(0.0);
        }
        match footing {
            Footing::Airborne => 0.0,
            Footing::Grounded => scaled_fall_damage(std::mem::take(&mut self.distance), forgiveness, multiplier),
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
        air: Some(blocks.air()),
        moving: None,
    };
    is_supported(&collision, eye - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0))
}

pub fn on_climbable(level: &Level, blocks: &BlockRegistry, dimension: i32, eye: Vec3) -> bool {
    let collision = BlockCollision {
        level,
        blocks,
        dimension,
        air: Some(blocks.air()),
        moving: None,
    };
    let feet = eye - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
    is_climbable(&collision, IVec3::new(feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32))
}

pub struct FallPlugin;

impl Plugin for FallPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Tick, (track_falls, tick_fall_protection).chain().in_set(DamageSet::Request));
    }
}

fn block_at(collision: &BlockCollision, block: IVec3) -> Option<i32> {
    collision.level.get_block(collision.dimension, block.x, block.y, block.z, 0)
}

fn fall_multiplier(collision: &BlockCollision, block: IVec3) -> Option<f32> {
    block_at(collision, block)
        .and_then(|id| collision.blocks.component::<FallDamageComponent>(id))
        .map(|component| component.multiplier)
}

fn is_climbable(collision: &BlockCollision, block: IVec3) -> bool {
    block_at(collision, block)
        .and_then(|id| collision.blocks.component::<ClimbableComponent>(id))
        .is_some_and(|component| component.climbable)
}

fn footprint(feet: Vec3) -> impl Iterator<Item = (i32, i32)> {
    let (min_x, max_x) = ((feet.x - PLAYER_HALF_WIDTH).floor() as i32, (feet.x + PLAYER_HALF_WIDTH).floor() as i32);
    let (min_z, max_z) = ((feet.z - PLAYER_HALF_WIDTH).floor() as i32, (feet.z + PLAYER_HALF_WIDTH).floor() as i32);
    (min_x..=max_x).flat_map(move |x| (min_z..=max_z).map(move |z| (x, z)))
}

fn landing_multiplier(collision: &BlockCollision, feet: Vec3) -> f32 {
    let below = (feet.y - GROUND_TOLERANCE).floor() as i32;
    fall_multiplier(collision, IVec3::new(feet.x.floor() as i32, below, feet.z.floor() as i32)).unwrap_or(1.0)
}

fn is_supported(collision: &BlockCollision, feet: Vec3) -> bool {
    let (min_x, max_x) = ((feet.x - PLAYER_HALF_WIDTH).floor() as i32, (feet.x + PLAYER_HALF_WIDTH).floor() as i32);
    let (min_z, max_z) = ((feet.z - PLAYER_HALF_WIDTH).floor() as i32, (feet.z + PLAYER_HALF_WIDTH).floor() as i32);
    let below = (feet.y - GROUND_TOLERANCE).floor() as i32;

    (min_x..=max_x).any(|x| {
        (min_z..=max_z).any(|z| {
            (below - 1..=below).any(|y| {
                let mut supports = false;
                collision.collision_boxes(IVec3::new(x, y, z), &mut |box_min, box_max| {
                    supports |= box_min.x < feet.x + PLAYER_HALF_WIDTH
                        && box_max.x > feet.x - PLAYER_HALF_WIDTH
                        && box_min.z < feet.z + PLAYER_HALF_WIDTH
                        && box_max.z > feet.z - PLAYER_HALF_WIDTH
                        && box_max.y >= feet.y - GROUND_TOLERANCE
                        && box_min.y <= feet.y + GROUND_TOLERANCE;
                });
                supports
            })
        })
    })
}

fn is_cushioned(collision: &BlockCollision, feet: Vec3) -> bool {
    let layers = [feet.y.floor() as i32, (feet.y + 1.0).floor() as i32];
    let centre = (feet.x.floor() as i32, feet.z.floor() as i32);
    let inside_cushion = footprint(feet).any(|(x, z)| layers.iter().any(|&y| fall_multiplier(collision, IVec3::new(x, y, z)) == Some(0.0)));
    inside_cushion || layers.iter().any(|&y| is_climbable(collision, IVec3::new(centre.0, y, centre.1)))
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
    &'static mut Locomotion,
    Option<&'static PlayerFlags>,
    Option<&'static FallProtection>,
);

type Protected = (Entity, &'static mut FallProtection, &'static Locomotion, &'static PendingTeleport);

pub fn tick_fall_protection(mut protected: Query<Protected, With<Player>>, mut commands: Commands) {
    for (entity, mut protection, locomotion, pending) in &mut protected {
        protection.ticks += 1;
        if protection.expired(locomotion.grounded, pending.is_pending()) {
            commands.entity(entity).remove::<FallProtection>();
        }
    }
}

pub fn track_falls(
    level: Res<Level>,
    blocks: Res<BlockRegistry>,
    moving: Option<Res<MovingShapes>>,
    mut players: Query<Falling, (With<Player>, Without<Dead>)>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
) {
    let air = Some(blocks.air());
    for (entity, transform, dimension, gamemode, pending, mut tracker, effects, mut locomotion, flags, protection) in &mut players {
        let landing = locomotion.take_landing();
        if pending.is_pending() || gamemode.invulnerable() || (!locomotion.simulated && flags.is_some_and(|flags| flags.gliding)) {
            tracker.reset();
            continue;
        }

        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: dimension.0,
            air,
            moving: moving.as_deref(),
        };
        let damage = if locomotion.simulated {
            tracker.reset();
            landing.map_or(0.0, |landing| {
                let multiplier = landing.block.and_then(|block| fall_multiplier(&collision, block)).unwrap_or(1.0);
                let feet_y = transform.position.y - PLAYER_EYE_HEIGHT;
                let distance = protection.map_or(landing.distance, |protection| protection.effective_distance(feet_y, landing.distance));
                scaled_fall_damage(distance, effects.jump_boost_level(), multiplier)
            })
        } else {
            let feet = transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
            let footing = resolve_footing(is_cushioned(&collision, feet), locomotion.grounded);
            let multiplier = if footing == Footing::Grounded { landing_multiplier(&collision, feet) } else { 1.0 };
            if let (Some(protection), Footing::Grounded) = (protection, footing) {
                let limit = protection.effective_distance(feet.y, tracker.distance());
                tracker.cap_distance(limit);
            }
            tracker.update_landing(feet.y, footing, effects.fall_forgiveness(), multiplier)
        };
        if damage > 0.0 {
            requests.write(DamageRequest::new(ids.allocate(), entity, damage, DamageSource::Fall));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_is_the_distance_past_three_blocks_truncated() {
        assert_eq!(fall_damage(0.0), 0.0);
        assert_eq!(fall_damage(3.0), 0.0);
        assert_eq!(fall_damage(3.1), 0.0);
        assert_eq!(fall_damage(4.9), 1.0);
        assert_eq!(fall_damage(4.0), 1.0);
        assert_eq!(fall_damage(6.0), 3.0);
        assert_eq!(fall_damage(23.0), 20.0);
        assert_eq!(fall_damage(f32::NAN), 0.0);
        assert_eq!(fall_damage(f32::INFINITY), 0.0);
    }

    #[test]
    fn landing_blocks_scale_the_fall_distance() {
        assert_eq!(scaled_fall_damage(23.0, 0.0, 0.2), 1.0);
        assert_eq!(scaled_fall_damage(23.0, 0.0, 0.5), 8.0);
        assert_eq!(scaled_fall_damage(5.0, 0.0, 0.2), 0.0);
        assert_eq!(scaled_fall_damage(23.0, 0.0, 0.0), 0.0);

        let mut tracker = FallTracker::default();
        tracker.update(30.0, Footing::Airborne);
        assert_eq!(tracker.update_landing(10.0, Footing::Grounded, 0.0, 0.5), 7.0);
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
