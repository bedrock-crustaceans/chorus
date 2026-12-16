use crate::actor::physics::{MovingShapes, Physics};
use crate::actor::ticking::Ticking;
use crate::entity::components::transform::Transform;
use crate::level::{DimensionId, Dimensions};
use crate::movement::parameters::ActorSize;
use crate::movement::profile::vanilla::{MOB_AIR_SPEED, mob_parameters};
use crate::movement::{Driver, MobControl, MovementState, ParametricSimulator, TravelType};
use crate::player::health::Dead;
use crate::player::movement::MovementAbilities;
use crate::player::movement::world::LevelCollision;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Component, Query, Res, Resource, With, Without};
use glam::Vec3;

pub const DEFAULT_MAX_TURN: f32 = 30.0;
const ARRIVAL_DISTANCE_SQ: f32 = 0.1;
const ARRIVAL_HEIGHT: f32 = 0.25;
const SPEED_RAMP: f32 = 0.1;
const SLOW_DISTANCE_SQ: f32 = 1.0;
const SLOWEST_FRACTION: f32 = 0.5;
const DESCENT_SPEED_CAP: f32 = 0.25;
const WATER_JUMP_HEIGHT: f32 = 0.009;
const TURN_RADIUS_SCALE: f32 = 0.25;
const TURN_RADIUS_RANGE: (f32, f32) = (0.05, 0.25);

#[derive(Resource)]
pub struct MobSimulator(pub ParametricSimulator);

impl Default for MobSimulator {
    fn default() -> Self {
        Self(ParametricSimulator::new(mob_parameters()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub position: Vec3,
    pub speed_modifier: f32,
    pub final_node: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveControl {
    pub wanted: Option<Wanted>,
    pub current_speed: f32,
    pub max_turn: f32,
}

impl Default for MoveControl {
    fn default() -> Self {
        Self {
            wanted: None,
            current_speed: 0.0,
            max_turn: DEFAULT_MAX_TURN,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveCommand {
    pub yaw: f32,
    pub speed: f32,
    pub jumping: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct MobBody {
    pub position: Vec3,
    pub yaw: f32,
    pub on_ground: bool,
    pub in_water: bool,
    pub width: f32,
    pub height: f32,
    pub step_height: f32,
    pub movement: f32,
}

impl MoveControl {
    pub fn set_wanted(&mut self, position: Vec3, speed_modifier: f32, final_node: bool) {
        self.wanted = Some(Wanted { position, speed_modifier, final_node });
    }

    pub fn tick(&mut self, body: &MobBody) -> Option<MoveCommand> {
        let Some(wanted) = self.wanted else {
            self.current_speed = 0.0;
            return None;
        };
        let offset = wanted.position - body.position;
        if offset.length_squared() < ARRIVAL_DISTANCE_SQ && offset.y < ARRIVAL_HEIGHT {
            self.wanted = None;
            return None;
        }
        let speed = body.movement * wanted.speed_modifier;
        let yaw = self.y_rotation(body, offset, speed);
        let speed = self.move_speed(body, &wanted, speed);
        let step = if body.in_water { WATER_JUMP_HEIGHT } else { body.step_height };
        let jumping = offset.y > step && offset.x * offset.x + offset.z * offset.z < body.width.max(1.0);
        Some(MoveCommand { yaw, speed, jumping })
    }

    fn y_rotation(&self, body: &MobBody, offset: Vec3, speed: f32) -> f32 {
        let radius = (body.width * TURN_RADIUS_SCALE).clamp(TURN_RADIUS_RANGE.0, TURN_RADIUS_RANGE.1);
        if offset.x * offset.x + offset.z * offset.z <= radius * radius {
            return body.yaw;
        }
        let target = offset.z.atan2(offset.x).to_degrees() - 90.0;
        let current = self.current_speed;
        let max_delta = if current > 0.0 && current < speed {
            (self.max_turn / (current / speed)).clamp(self.max_turn, 2.0 * self.max_turn)
        } else {
            self.max_turn
        };
        clamp_rotate(body.yaw, target, max_delta)
    }

    fn move_speed(&mut self, body: &MobBody, wanted: &Wanted, speed: f32) -> f32 {
        let reference = if body.on_ground { body.position } else { body.position + Vec3::new(0.0, body.height * 0.5, 0.0) };
        let distance_sq = (reference - wanted.position).length_squared();
        let current = self.current_speed;
        let mut next = if wanted.final_node && distance_sq < SLOW_DISTANCE_SQ {
            (SLOWEST_FRACTION * speed).max(speed - speed * (1.0 - distance_sq))
        } else if current < speed {
            speed.min(current + SPEED_RAMP * speed)
        } else {
            speed
        };
        if wanted.position.y < body.position.y && next > DESCENT_SPEED_CAP {
            let movement = body.movement;
            next = DESCENT_SPEED_CAP.min(if current > movement { movement.max(current - SPEED_RAMP * speed) } else { DESCENT_SPEED_CAP });
        }
        self.current_speed = next;
        next
    }
}

pub fn clamp_rotate(current: f32, target: f32, max_delta: f32) -> f32 {
    current + wrap_degrees(target - current).clamp(-max_delta, max_delta)
}

fn wrap_degrees(angle: f32) -> f32 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ArmorKnockbackResistance(pub f32);

#[derive(Component, Clone, Debug)]
pub struct MobMovement {
    pub state: MovementState,
    pub control: MobControl,
    pub move_control: MoveControl,
    pub movement: f32,
    pub knockback_resistance: f32,
    pub width: f32,
    pub height: f32,
}

impl MobMovement {
    pub fn new(width: f32, height: f32, movement: f32, knockback_resistance: f32) -> Self {
        let mut state = MovementState {
            driver: Driver::Mob { speed: 0.0, air_speed: MOB_AIR_SPEED },
            ..MovementState::default()
        };
        state.dimensions = ActorSize {
            half_width: width * 0.5,
            height,
            eye_height: height,
            breathing_height: height,
        };
        Self {
            state,
            control: MobControl::default(),
            move_control: MoveControl::default(),
            movement,
            knockback_resistance,
            width,
            height,
        }
    }

    pub fn blocked(&self) -> bool {
        self.state.horizontal_collision
    }

    fn body(&self, simulator: &ParametricSimulator, yaw: f32) -> MobBody {
        MobBody {
            position: self.state.position,
            yaw,
            on_ground: self.state.on_ground,
            in_water: self.state.travel == TravelType::Water,
            width: self.width,
            height: self.height,
            step_height: simulator.parameters.body.step_height,
            movement: self.movement,
        }
    }
}

type MovingMob = (
    &'static mut MobMovement,
    &'static mut Transform,
    &'static DimensionId,
    Option<&'static mut Physics>,
    Option<&'static MovementAbilities>,
);

pub fn move_mobs(simulator: Res<MobSimulator>, level: Option<Dimensions>, blocks: Res<BlockRegistry>, moving: Option<Res<MovingShapes>>, mut mobs: Query<MovingMob, (Without<Dead>, With<Ticking>)>) {
    let Some(level) = level else { return };
    let air = Some(blocks.air());
    for (mut mob, mut transform, dimension, physics, abilities) in &mut mobs {
        let world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: *dimension,
            air,
            moving: moving.as_deref(),
            collidables: &[],
        };
        let mob = &mut *mob;
        mob.state.position = transform.position;
        mob.state.velocity = transform.velocity;
        mob.state.rotation = transform.rotation;
        mob.state.effects.walks_on_powder_snow = abilities.is_some_and(|abilities| abilities.walks_on_powder_snow);
        let output = simulator.0.step_mob(&mut mob.state, &mut mob.control, &world);
        if output.position != transform.position {
            transform.position = output.position;
        }
        if output.velocity != transform.velocity {
            transform.velocity = output.velocity;
        }
        if let Some(mut physics) = physics
            && physics.on_ground != output.on_ground
        {
            physics.on_ground = output.on_ground;
        }
    }
}

pub fn control_mobs(simulator: Res<MobSimulator>, mut mobs: Query<(&mut MobMovement, &mut Transform), (Without<Dead>, With<Ticking>)>) {
    for (mut mob, mut transform) in &mut mobs {
        let mob = &mut *mob;
        let body = mob.body(&simulator.0, transform.rotation.y);
        mob.control.local.z = 0.0;
        mob.control.jumping = false;
        let Some(command) = mob.move_control.tick(&body) else { continue };
        mob.control.local.z = command.speed;
        mob.control.jumping = command.jumping;
        if let Driver::Mob { speed, .. } = &mut mob.state.driver {
            *speed = command.speed;
        }
        if command.yaw != transform.rotation.y {
            transform.rotation.y = command.yaw;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(position: Vec3) -> MobBody {
        MobBody {
            position,
            yaw: 0.0,
            on_ground: true,
            in_water: false,
            width: 0.9,
            height: 0.9,
            step_height: 0.5625,
            movement: 0.25,
        }
    }

    #[test]
    fn the_speed_ramps_up_by_a_tenth_per_tick() {
        let mut control = MoveControl::default();
        control.set_wanted(Vec3::new(0.0, 0.0, 20.0), 1.0, true);
        let speeds: Vec<f32> = (0..11).map(|_| control.tick(&body(Vec3::ZERO)).unwrap().speed).collect();
        assert!((speeds[0] - 0.025).abs() < 1e-6);
        assert!((speeds[4] - 0.125).abs() < 1e-6);
        assert!((speeds[10] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_goal_multiplier_scales_the_movement_attribute() {
        let mut control = MoveControl {
            current_speed: 1.0,
            ..MoveControl::default()
        };
        control.set_wanted(Vec3::new(0.0, 0.0, 20.0), 1.25, true);
        assert!((control.tick(&body(Vec3::ZERO)).unwrap().speed - 0.3125).abs() < 1e-6);
    }

    #[test]
    fn turning_is_limited_to_thirty_degrees_at_full_speed() {
        let mut control = MoveControl {
            current_speed: 0.25,
            ..MoveControl::default()
        };
        control.set_wanted(Vec3::new(10.0, 0.0, 0.0), 1.0, true);
        assert_eq!(control.tick(&body(Vec3::ZERO)).unwrap().yaw, -30.0);
    }

    #[test]
    fn turning_is_faster_while_the_speed_ramps() {
        let mut control = MoveControl {
            current_speed: 0.125,
            ..MoveControl::default()
        };
        control.set_wanted(Vec3::new(10.0, 0.0, 0.0), 1.0, true);
        assert_eq!(control.tick(&body(Vec3::ZERO)).unwrap().yaw, -60.0);
    }

    #[test]
    fn the_yaw_faces_the_wanted_position_the_way_bedrock_does() {
        let mut control = MoveControl::default();
        control.set_wanted(Vec3::new(0.0, 0.0, 10.0), 1.0, true);
        assert_eq!(control.tick(&body(Vec3::ZERO)).unwrap().yaw, 0.0);
    }

    #[test]
    fn the_mob_slows_down_near_the_final_node_and_stops_on_arrival() {
        let mut control = MoveControl {
            current_speed: 0.25,
            ..MoveControl::default()
        };
        control.set_wanted(Vec3::new(0.0, 0.0, 0.5), 1.0, true);
        assert!((control.tick(&body(Vec3::ZERO)).unwrap().speed - 0.125).abs() < 1e-6);
        control.set_wanted(Vec3::new(0.0, 0.0, 0.3), 1.0, true);
        assert!(control.tick(&body(Vec3::ZERO)).is_none());
        assert!(control.wanted.is_none());
        assert!(control.tick(&body(Vec3::ZERO)).is_none());
        assert_eq!(control.current_speed, 0.0);
    }

    #[test]
    fn a_node_above_the_step_height_and_close_by_makes_the_mob_jump() {
        let mut control = MoveControl::default();
        control.set_wanted(Vec3::new(0.0, 1.0, 0.8), 1.0, false);
        assert!(control.tick(&body(Vec3::ZERO)).unwrap().jumping);
        control.set_wanted(Vec3::new(0.0, 0.5, 0.8), 1.0, false);
        assert!(!control.tick(&body(Vec3::ZERO)).unwrap().jumping);
    }

    #[test]
    fn going_down_caps_the_speed() {
        let mut control = MoveControl {
            current_speed: 0.35,
            ..MoveControl::default()
        };
        let fast = MobBody { movement: 0.35, ..body(Vec3::ZERO) };
        control.set_wanted(Vec3::new(0.0, -2.0, 20.0), 1.0, true);
        assert_eq!(control.tick(&fast).unwrap().speed, 0.25);
    }
}
