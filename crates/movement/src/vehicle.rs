use crate::collision::{Bounds, is_free};
use crate::trig::{DEGREES_TO_RADIANS, table_cos, table_sin};
use crate::world::{CollisionWorld, Fluid};
use chorus_math::Aabb;
use glam::{IVec3, Vec2, Vec3};

pub const FREE_PASSENGER_YAW: f32 = 181.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub position: Vec3,
    pub min_riders: u8,
    pub max_riders: u8,
    pub lock_rotation: Option<f32>,
}

impl Seat {
    pub fn offset(&self, scale: f32, riding_height: f32) -> Vec3 {
        Vec3::new(self.position.x * scale, self.position.y * scale + riding_height, self.position.z * scale)
    }

    pub fn applies(&self, riders: usize) -> bool {
        (usize::from(self.min_riders)..=usize::from(self.max_riders)).contains(&riders)
    }
}

pub fn seat_for(seats: &[Seat], riders: usize, index: usize) -> Option<&Seat> {
    seats.iter().filter(|seat| seat.applies(riders)).nth(index)
}

pub fn passenger_position(vehicle: Vec3, vehicle_yaw: f32, offset: Vec3) -> Vec3 {
    let angle = -vehicle_yaw * DEGREES_TO_RADIANS;
    let (sin, cos) = angle.sin_cos();
    vehicle + Vec3::new(offset.x * cos + offset.z * sin, offset.y, offset.z * cos - offset.x * sin)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassengerRotation {
    pub centre: f32,
    pub limit: f32,
}

impl PassengerRotation {
    pub const FREE: Self = Self {
        centre: 0.0,
        limit: FREE_PASSENGER_YAW,
    };

    pub fn locked(vehicle_yaw: f32, seat_rotation: f32, limit: f32) -> Self {
        Self {
            centre: vehicle_yaw + seat_rotation,
            limit,
        }
    }

    pub fn clamp(&self, yaw: f32) -> f32 {
        if self.limit >= FREE_PASSENGER_YAW {
            return yaw;
        }
        self.centre + wrap_degrees(yaw - self.centre).clamp(-self.limit, self.limit)
    }
}

pub fn wrap_degrees(angle: f32) -> f32 {
    let wrapped = angle.rem_euclid(360.0);
    if wrapped >= 180.0 { wrapped - 360.0 } else { wrapped }
}

pub fn lerp_rotate(from: f32, to: f32, amount: f32) -> f32 {
    from + wrap_degrees(to - from) * amount
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleInputIntent {
    pub controlled_by_player: bool,
    pub client_predicted: bool,
    pub rotation: Vec2,
    pub local: Vec3,
    pub paddle_forces: [f32; 2],
    pub paddling: [bool; 2],
    pub jump_amount: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiddenTravel {
    pub pitch: f32,
    pub yaw: f32,
    pub local: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringParameters {
    pub max_angle: f32,
    pub angle_range: f32,
    pub min_rate: f32,
    pub rate_scale: f32,
    pub pitch_scale: f32,
    pub strafe_scale: f32,
    pub backward_scale: f32,
}

pub const STEERING: SteeringParameters = SteeringParameters {
    max_angle: 45.0,
    angle_range: 90.0,
    min_rate: 0.18,
    rate_scale: 0.7,
    pitch_scale: 0.5,
    strafe_scale: 0.5,
    backward_scale: 0.25,
};

pub fn ridden_travel(parameters: &SteeringParameters, vehicle_yaw: f32, intent: &VehicleInputIntent) -> RiddenTravel {
    let target = intent.rotation.y;
    let yaw = if intent.controlled_by_player {
        let difference = wrap_degrees(target - vehicle_yaw).abs().min(parameters.max_angle);
        let rate = ((parameters.max_angle - difference) / parameters.angle_range).max(parameters.min_rate);
        lerp_rotate(vehicle_yaw, target, rate * parameters.rate_scale)
    } else {
        target
    };
    let forward = if intent.local.z <= 0.0 { intent.local.z * parameters.backward_scale } else { intent.local.z };
    RiddenTravel {
        pitch: intent.rotation.x * parameters.pitch_scale,
        yaw,
        local: Vec3::new(intent.local.x * parameters.strafe_scale, intent.local.y, forward),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoalSteering {
    pub fractional_rotation: f32,
    pub rotation_limit: f32,
    pub speed_multiplier: f32,
}

impl GoalSteering {
    pub fn yaw(&self, mob_yaw: f32, rider_yaw: f32) -> f32 {
        let turn = (wrap_degrees(rider_yaw - mob_yaw) * self.fractional_rotation).clamp(-self.rotation_limit, self.rotation_limit);
        wrap_degrees(mob_yaw + turn)
    }

    pub fn speed(&self, movement: f32) -> f32 {
        movement * self.speed_multiplier
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoatParameters {
    pub paddle_force: f32,
    pub paddle_torque: f32,
    pub torque_scale: f32,
    pub stationary_speed_sq: f32,
    pub stationary_torque_boost: f32,
    pub water_friction: f32,
    pub out_of_control_ticks: u32,
    pub row_time_wrap: f32,
    pub back_paddle_scale: f32,
}

pub const BOAT: BoatParameters = BoatParameters {
    paddle_force: 0.01375,
    paddle_torque: 3.0,
    torque_scale: 10.0,
    stationary_speed_sq: 0.010000001,
    stationary_torque_boost: 1.6,
    water_friction: 0.9,
    out_of_control_ticks: 25,
    row_time_wrap: 1000.0,
    back_paddle_scale: -0.15,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paddle {
    pub row_time: f32,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoatState {
    pub in_air: bool,
    pub out_of_control_ticks: u32,
    pub angular_velocity: f32,
    pub inv_friction: f32,
    pub leashed_air_friction: f32,
    pub paddles: [Paddle; 2],
}

impl Default for BoatState {
    fn default() -> Self {
        Self {
            in_air: true,
            out_of_control_ticks: 0,
            angular_velocity: 0.0,
            inv_friction: 1.0,
            leashed_air_friction: 1.0,
            paddles: [Paddle::default(); 2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoatMedium {
    Floating,
    Resurfacing,
    InLiquid,
    Air,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoatSurroundings {
    pub medium: BoatMedium,
    pub on_ground: bool,
    pub ground_friction: f32,
    pub out_of_control_flag: bool,
    pub leashed: bool,
}

pub fn boat_friction(parameters: &BoatParameters, boat: &mut BoatState, velocity: &mut Vec3, surroundings: &BoatSurroundings) {
    boat.in_air = true;
    boat.inv_friction = if surroundings.leashed { boat.leashed_air_friction } else { 1.0 };
    match surroundings.medium {
        BoatMedium::Floating => {
            boat.in_air = false;
            boat.inv_friction = parameters.water_friction;
            if !surroundings.out_of_control_flag {
                boat.out_of_control_ticks = 0;
            }
        }
        BoatMedium::Resurfacing => {
            boat.in_air = false;
            boat.inv_friction = parameters.water_friction;
            boat.out_of_control_ticks += 1;
        }
        BoatMedium::InLiquid => {
            boat.in_air = false;
            boat.inv_friction = parameters.water_friction;
        }
        BoatMedium::Air if surroundings.on_ground => boat.inv_friction = surroundings.ground_friction,
        BoatMedium::Air => {}
    }
    velocity.x *= boat.inv_friction;
    velocity.z *= boat.inv_friction;
    boat.angular_velocity *= boat.inv_friction;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoatControl {
    Steered,
    Idle,
    EjectPassengers,
}

pub fn boat_control(parameters: &BoatParameters, boat: &mut BoatState, velocity: &mut Vec3, yaw: &mut f32, intent: Option<&VehicleInputIntent>) -> BoatControl {
    if boat.out_of_control_ticks >= parameters.out_of_control_ticks {
        return BoatControl::EjectPassengers;
    }
    let Some(intent) = intent else {
        return BoatControl::Idle;
    };
    let mut force = Vec3::ZERO;
    let mut torque = 0.0;
    for (index, paddle) in boat.paddles.iter_mut().enumerate() {
        let push = intent.paddle_forces[index] * parameters.paddle_force;
        if push == 0.0 {
            *paddle = Paddle::default();
            continue;
        }
        if !boat.in_air {
            force.z += push;
            torque += if index == 0 { parameters.paddle_torque } else { -parameters.paddle_torque };
        }
        paddle.active = true;
        paddle.row_time += push;
        if paddle.row_time > parameters.row_time_wrap {
            paddle.row_time -= parameters.row_time_wrap;
        }
    }
    if velocity.x * velocity.x + velocity.z * velocity.z < parameters.stationary_speed_sq && torque != 0.0 {
        force *= boat.inv_friction;
        torque *= parameters.stationary_torque_boost;
    }
    boat.angular_velocity = (boat.angular_velocity + torque * parameters.torque_scale) * boat.inv_friction;
    *yaw += boat.angular_velocity;
    let angle = (90.0 - *yaw) * DEGREES_TO_RADIANS;
    let (sin, cos) = angle.sin_cos();
    velocity.x = (velocity.x + force.x * cos + force.z * sin) * boat.inv_friction;
    velocity.y += force.y;
    velocity.z = (velocity.z + force.z * cos - force.x * sin) * boat.inv_friction;
    BoatControl::Steered
}

pub fn paddle_forces(parameters: &BoatParameters, movement: Vec2, forward_held: bool) -> [f32; 2] {
    let mut x = movement.x;
    let y = if forward_held { 1.0 } else { movement.y }.clamp(-1.0, 1.0);
    let mut magnitude = (x * x + y * y).sqrt();
    if y < 0.0 {
        x = -x;
        magnitude *= parameters.back_paddle_scale;
    }
    let left = if x > 1.0 { 0.0 } else { (1.0 - x.max(0.0)) * magnitude };
    let right = (x.clamp(-1.0, 0.0) + 1.0) * magnitude;
    [left, right]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuoyancyMotion {
    None,
    Waves,
    Bobbing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Buoyancy {
    pub base: f32,
    pub motion: BuoyancyMotion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancyParameters {
    pub depth_scale: f32,
    pub depth_bias: f32,
    pub wave_height: f32,
    pub bob_frequency: f32,
    pub bob_bias: f32,
    pub bob_height: f32,
    pub damping: f32,
    pub lift_bias: f32,
    pub lift_scale: f32,
    pub max_rise: f32,
}

pub const BUOYANCY: BuoyancyParameters = BuoyancyParameters {
    depth_scale: 0.9,
    depth_bias: 0.1,
    wave_height: 0.035,
    bob_frequency: 0.31415927,
    bob_bias: 1.2,
    bob_height: 0.5,
    damping: 0.7,
    lift_bias: 0.1,
    lift_scale: 0.15,
    max_rise: 0.05,
};

pub fn can_float(world: &dyn CollisionWorld, position: Vec3) -> bool {
    let block = position.floor().as_ivec3();
    world.properties(block).liquid.is_some_and(|liquid| position.y < liquid.surface(block.y)) && world.properties(block + IVec3::Y).liquid.is_none()
}

pub fn needs_to_resurface(world: &dyn CollisionWorld, position: Vec3) -> bool {
    let block = position.floor().as_ivec3();
    world.properties(block).liquid.is_some() && world.properties(block + IVec3::Y).liquid.is_some()
}

pub fn float(parameters: &BuoyancyParameters, buoyancy: &Buoyancy, world: &dyn CollisionWorld, position: Vec3, timer: f32, velocity: &mut f32) {
    let (lift, wave) = if can_float(world, position) {
        let lift = ((buoyancy.base - position.y.fract().rem_euclid(1.0)) * parameters.depth_scale + parameters.depth_bias).clamp(0.0, 1.0);
        if lift == 0.0 {
            return;
        }
        let wave = match buoyancy.motion {
            BuoyancyMotion::None => 0.0,
            BuoyancyMotion::Waves => (timer.sin() + 1.0) * parameters.wave_height,
            BuoyancyMotion::Bobbing => ((timer * parameters.bob_frequency).sin() + parameters.bob_bias) * parameters.bob_height,
        };
        (lift, wave)
    } else if needs_to_resurface(world, position) {
        (1.0, 0.0)
    } else {
        return;
    };
    *velocity *= parameters.damping;
    let target = (lift - wave - parameters.lift_bias) * parameters.lift_scale;
    *velocity = target.min(*velocity + parameters.max_rise);
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JumpCharge {
    pub counter: i32,
    pub scale: f32,
}

pub const JUMP_RELEASE_COUNTER: i32 = -10;

impl JumpCharge {
    pub fn tick(&mut self, held: bool) -> Option<i32> {
        if !held {
            self.counter = JUMP_RELEASE_COUNTER;
            return Some((self.scale * 100.0).floor() as i32);
        }
        let ticks = self.counter;
        self.counter += 1;
        self.scale = if ticks <= 8 { (ticks + 1) as f32 * 0.1 } else { 0.8 + 0.1 * 2.0 / (ticks - 8) as f32 };
        None
    }
}

pub fn ridden_jump_power(amount: i32) -> f32 {
    let amount = amount.max(0);
    if amount >= 90 { 1.0 } else { 0.4 + amount as f32 * 0.4 / 90.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinecartParameters {
    pub rider_push: f32,
    pub rider_push_below_sq: f32,
    pub slope: f32,
    pub max_rail_speed: f32,
    pub brake_below_sq: f32,
    pub brake: f32,
    pub powered_boost: f32,
    pub powered_moving: f32,
    pub powered_kick: f32,
    pub water_scale: f32,
    pub slowdown_ridden: f32,
    pub slowdown_empty: f32,
    pub off_rail_ground: f32,
}

pub const MINECART: MinecartParameters = MinecartParameters {
    rider_push: 0.1,
    rider_push_below_sq: 0.01,
    slope: 0.0078125,
    max_rail_speed: 2.0,
    brake_below_sq: 0.0009,
    brake: 0.5,
    powered_boost: 0.06,
    powered_moving: 0.01,
    powered_kick: 0.02,
    water_scale: 0.75,
    slowdown_ridden: 0.997,
    slowdown_empty: 0.96,
    off_rail_ground: 0.5,
};

pub fn rider_push(parameters: &MinecartParameters, velocity: &mut Vec3, rider_forward: f32, rider_yaw: f32) {
    if rider_forward > 0.0 && velocity.x * velocity.x + velocity.z * velocity.z < parameters.rider_push_below_sq {
        let (sin, cos) = (rider_yaw * DEGREES_TO_RADIANS).sin_cos();
        velocity.x += -sin * parameters.rider_push;
        velocity.z += cos * parameters.rider_push;
    }
}

pub fn brake(parameters: &MinecartParameters, velocity: &mut Vec3) {
    if velocity.x * velocity.x + velocity.z * velocity.z >= parameters.brake_below_sq {
        velocity.x *= parameters.brake;
        velocity.z *= parameters.brake;
        velocity.y = 0.0;
    } else {
        *velocity = Vec3::ZERO;
    }
}

pub fn powered_boost(parameters: &MinecartParameters, velocity: Vec3, kick_direction: Option<Vec3>) -> Vec3 {
    let speed = velocity.length();
    if speed > parameters.powered_moving {
        velocity + velocity / speed * parameters.powered_boost
    } else {
        kick_direction.map_or(velocity, |direction| velocity + direction * parameters.powered_kick)
    }
}

pub fn natural_slowdown(parameters: &MinecartParameters, velocity: &mut Vec3, ridden: bool) {
    let factor = if ridden { parameters.slowdown_ridden } else { parameters.slowdown_empty };
    velocity.x *= factor;
    velocity.z *= factor;
    velocity.y = 0.0;
}

pub fn off_rail(parameters: &MinecartParameters, velocity: &mut Vec3, max_speed: f32, on_ground: bool) {
    velocity.x = velocity.x.clamp(-max_speed, max_speed);
    velocity.z = velocity.z.clamp(-max_speed, max_speed);
    if on_ground {
        velocity.x *= parameters.off_rail_ground;
        velocity.z *= parameters.off_rail_ground;
    }
}

pub fn clamp_rail_speed(velocity: &mut Vec3, max_speed: f32) {
    velocity.x = velocity.x.clamp(-max_speed, max_speed);
    velocity.z = velocity.z.clamp(-max_speed, max_speed);
}

pub const DISMOUNT_ANGLES: [f32; 5] = [0.0, 22.5, -22.5, 45.0, -45.0];

pub fn escape_vector(vehicle_width: f32, passenger_width: f32, yaw: f32) -> Vec3 {
    let distance = (vehicle_width + passenger_width + f32::EPSILON) / 2.0;
    let radians = yaw * DEGREES_TO_RADIANS;
    let (x, z) = (-table_sin(radians), table_cos(radians));
    let scale = x.abs().max(z.abs());
    Vec3::new(x * distance / scale, 0.0, z * distance / scale)
}

pub fn dismount_by_look(world: &dyn CollisionWorld, vehicle: &Aabb, vehicle_position: Vec3, passenger: Bounds, yaw: f32) -> Option<Vec3> {
    let vehicle_width = vehicle.max.x - vehicle.min.x;
    let mut candidates = Vec::new();
    for angle in DISMOUNT_ANGLES {
        let escape = escape_vector(vehicle_width, passenger.half_width * 2.0, yaw + angle);
        let mut y = vehicle.max.y + 0.5;
        while y > vehicle.min.y - 0.5 {
            candidates.push(IVec3::new(
                (vehicle_position.x + escape.x).floor() as i32,
                y.floor() as i32,
                (vehicle_position.z + escape.z).floor() as i32,
            ));
            y -= 1.0;
        }
    }
    candidates.into_iter().find_map(|cell| {
        if world.properties(cell).fluid() == Some(Fluid::Lava) {
            return None;
        }
        let floor = floor_height(world, cell)?;
        let feet = Vec3::new(cell.x as f32 + 0.5, cell.y as f32 + floor, cell.z as f32 + 0.5);
        is_free(world, &passenger.at_feet(feet)).then_some(feet)
    })
}

fn floor_height(world: &dyn CollisionWorld, cell: IVec3) -> Option<f32> {
    let base = cell.y as f32;
    if let Some((_, max)) = world.collision_box(cell) {
        let height = max.y - base;
        return (height < 1.0).then_some(height);
    }
    let (_, below) = world.collision_box(cell - IVec3::Y)?;
    let height = below.y - base;
    (height >= 0.0).then_some(height)
}

pub fn eject_offsets(vehicle: Vec3, passenger: Vec3) -> Vec<Vec3> {
    let difference = (passenger - vehicle).with_y(0.0);
    let forward = if difference.length_squared() <= 9.801e-5 {
        Vec3::NEG_X
    } else if difference.x.abs() >= difference.z.abs() {
        Vec3::new(difference.x.signum(), 0.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, difference.z.signum())
    };
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let horizontal = [right, -right, right - forward, -right - forward, right + forward, forward - right, -forward, forward];
    [0.0, 1.0, -1.0].into_iter().flat_map(|y| horizontal.map(|offset| offset + Vec3::Y * y)).collect()
}

pub fn eject_position(world: &dyn CollisionWorld, vehicle: Vec3, passenger: Vec3, bounds: Bounds) -> Option<Vec3> {
    let placed = Bounds {
        half_width: (bounds.half_width * 2.0).min(1.0) / 2.0,
        ..bounds
    };
    eject_offsets(vehicle, passenger)
        .into_iter()
        .map(|offset| vehicle + offset)
        .find(|feet| is_free(world, &placed.at_feet(*feet)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn a_seat_rotates_with_the_vehicle() {
        let position = passenger_position(Vec3::ZERO, 90.0, Vec3::new(0.0, 0.5, 1.0));
        assert!(close(position.x, -1.0) && close(position.y, 0.5) && close(position.z, 0.0), "{position}");
    }

    #[test]
    fn seats_are_chosen_by_rider_count() {
        let seats = [
            Seat {
                position: Vec3::new(0.0, -0.2, 0.0),
                min_riders: 0,
                max_riders: 1,
                lock_rotation: None,
            },
            Seat {
                position: Vec3::new(0.2, -0.2, 0.0),
                min_riders: 2,
                max_riders: 2,
                lock_rotation: None,
            },
            Seat {
                position: Vec3::new(-0.6, -0.2, 0.0),
                min_riders: 2,
                max_riders: 2,
                lock_rotation: None,
            },
        ];
        assert_eq!(seat_for(&seats, 1, 0).map(|seat| seat.position.x), Some(0.0));
        assert_eq!(seat_for(&seats, 2, 1).map(|seat| seat.position.x), Some(-0.6));
    }

    #[test]
    fn ridden_mobs_turn_gradually_towards_the_rider() {
        let intent = VehicleInputIntent {
            controlled_by_player: true,
            rotation: Vec2::new(20.0, 90.0),
            local: Vec3::new(1.0, 0.0, -1.0),
            ..VehicleInputIntent::default()
        };
        let travel = ridden_travel(&STEERING, 0.0, &intent);
        assert!(close(travel.yaw, 90.0 * 0.18 * 0.7));
        assert_eq!(travel.pitch, 10.0);
        assert_eq!(travel.local, Vec3::new(0.5, 0.0, -0.25));
        let near = ridden_travel(&STEERING, 80.0, &intent);
        assert!(close(near.yaw, 80.0 + 10.0 * (35.0 / 90.0) * 0.7));
    }

    #[test]
    fn paddling_forward_drives_both_paddles() {
        assert_eq!(paddle_forces(&BOAT, Vec2::new(0.0, 1.0), false), [1.0, 1.0]);
        assert_eq!(paddle_forces(&BOAT, Vec2::new(1.0, 0.0), false), [0.0, 1.0]);
        let back = paddle_forces(&BOAT, Vec2::new(0.0, -1.0), false);
        assert!(close(back[0], -0.15) && close(back[1], -0.15));
    }

    #[test]
    fn a_floating_boat_accelerates_forward() {
        let mut boat = BoatState::default();
        let mut velocity = Vec3::ZERO;
        let mut yaw = 0.0;
        let water = BoatSurroundings {
            medium: BoatMedium::Floating,
            on_ground: false,
            ground_friction: 0.6,
            out_of_control_flag: false,
            leashed: false,
        };
        let intent = VehicleInputIntent {
            paddle_forces: [1.0, 1.0],
            ..VehicleInputIntent::default()
        };
        boat_friction(&BOAT, &mut boat, &mut velocity, &water);
        assert_eq!(boat_control(&BOAT, &mut boat, &mut velocity, &mut yaw, Some(&intent)), BoatControl::Steered);
        assert!(close(velocity.x, 0.0275 * 0.9), "{velocity}");
        assert!(close(velocity.z, 0.0));
        assert_eq!(boat.angular_velocity, 0.0);
    }

    #[test]
    fn one_paddle_turns_a_still_boat_faster() {
        let mut boat = BoatState {
            in_air: false,
            inv_friction: 0.9,
            ..BoatState::default()
        };
        let mut velocity = Vec3::ZERO;
        let mut yaw = 0.0;
        let intent = VehicleInputIntent {
            paddle_forces: [1.0, 0.0],
            ..VehicleInputIntent::default()
        };
        boat_control(&BOAT, &mut boat, &mut velocity, &mut yaw, Some(&intent));
        assert!(close(boat.angular_velocity, 3.0 * 1.6 * 10.0 * 0.9));
        assert!(close(yaw, boat.angular_velocity));
    }

    #[test]
    fn a_boat_out_of_control_ejects_its_passengers() {
        let mut boat = BoatState {
            out_of_control_ticks: 25,
            ..BoatState::default()
        };
        let (mut velocity, mut yaw) = (Vec3::ZERO, 0.0);
        assert_eq!(boat_control(&BOAT, &mut boat, &mut velocity, &mut yaw, None), BoatControl::EjectPassengers);
    }

    #[test]
    fn the_jump_charge_peaks_then_decays() {
        let mut charge = JumpCharge::default();
        for _ in 0..9 {
            assert_eq!(charge.tick(true), None);
        }
        assert!(close(charge.scale, 0.9));
        charge.tick(true);
        assert!(close(charge.scale, 1.0));
        assert_eq!(charge.tick(false), Some(100));
        assert_eq!(charge.counter, JUMP_RELEASE_COUNTER);
        assert_eq!(ridden_jump_power(45), 0.6);
        assert_eq!(ridden_jump_power(95), 1.0);
    }

    #[test]
    fn minecart_rules() {
        let mut velocity = Vec3::ZERO;
        rider_push(&MINECART, &mut velocity, 1.0, 0.0);
        assert!(close(velocity.z, 0.1));
        let mut fast = Vec3::new(0.5, 0.1, 0.0);
        brake(&MINECART, &mut fast);
        assert_eq!(fast, Vec3::new(0.25, 0.0, 0.0));
        let mut slow = Vec3::new(0.02, 0.0, 0.0);
        brake(&MINECART, &mut slow);
        assert_eq!(slow, Vec3::ZERO);
        assert!(close(powered_boost(&MINECART, Vec3::new(0.1, 0.0, 0.0), None).x, 0.16));
        assert!(close(powered_boost(&MINECART, Vec3::ZERO, Some(Vec3::X)).x, 0.02));
        let mut ridden = Vec3::new(1.0, 1.0, 1.0);
        natural_slowdown(&MINECART, &mut ridden, true);
        assert_eq!(ridden, Vec3::new(0.997, 0.0, 0.997));
    }

    #[test]
    fn eject_offsets_start_to_the_side() {
        let offsets = eject_offsets(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0));
        assert_eq!(offsets.len(), 24);
        assert_eq!(offsets[0], Vec3::new(-1.0, 0.0, 0.0));
        assert_eq!(offsets[8].y, 1.0);
    }

    #[test]
    fn locked_seats_clamp_the_passenger_yaw() {
        let rotation = PassengerRotation::locked(90.0, 0.0, 30.0);
        assert_eq!(rotation.clamp(180.0), 120.0);
        assert_eq!(PassengerRotation::FREE.clamp(170.0), 170.0);
    }
}
