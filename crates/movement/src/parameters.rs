use crate::collision::Bounds;
use crate::pose::Pose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimensions {
    pub half_width: f32,
    pub height: f32,
    pub eye_height: f32,
}

impl Dimensions {
    pub fn bounds(&self) -> Bounds {
        Bounds {
            half_width: self.half_width,
            height: self.height,
        }
    }
}

impl Default for Dimensions {
    fn default() -> Self {
        crate::profile::vanilla::parameters().body.dimensions(Pose::Standing)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyParameters {
    pub half_width: f32,
    pub standing_height: f32,
    pub sneaking_height: f32,
    pub compact_height: f32,
    pub standing_eye_height: f32,
    pub sneaking_eye_drop: f32,
    pub compact_eye_height: f32,
}

impl BodyParameters {
    pub fn dimensions(&self, pose: Pose) -> Dimensions {
        let (height, eye_height) = match pose {
            Pose::Standing => (self.standing_height, self.standing_eye_height),
            Pose::Sneaking => (self.sneaking_height, self.standing_eye_height - self.sneaking_eye_drop),
            Pose::Compact => (self.compact_height, self.compact_eye_height),
        };
        Dimensions {
            half_width: self.half_width,
            height,
            eye_height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundParameters {
    pub sprint_multiplier: f32,
    pub sneak_impulse_cap: f32,
    pub air_speed: f32,
    pub sprint_air_speed: f32,
    pub gravity: f32,
    pub vertical_drag: f32,
    pub air_drag: f32,
    pub speed_scale: f32,
    pub jump_delay: u8,
    pub sprint_jump_impulse: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightParameters {
    pub base_speed: f32,
    pub base_vertical_speed: f32,
    pub sprint_factor: f32,
    pub vertical_drag: f32,
    pub up_gain: f32,
    pub up_slow_gain: f32,
    pub down_gain: f32,
    pub down_slow_gain: f32,
    pub creative_friction: f32,
    pub friction: f32,
    pub idle_threshold: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidParameters {
    pub water_drag: f32,
    pub sprint_drag: f32,
    pub water_gravity: f32,
    pub swim_up_speed: f32,
    pub sink_speed: f32,
    pub dive_pitch_threshold: f32,
    pub dive_factor: f32,
    pub swim_factor: f32,
    pub lava_drag: f32,
    pub lava_buoyancy: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlideParameters {
    pub gravity: f32,
    pub lift: f32,
    pub horizontal_drag: f32,
    pub vertical_drag: f32,
    pub descent_conversion: f32,
    pub pitch_up_conversion: f32,
    pub pitch_up_vertical_gain: f32,
    pub heading_alignment: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainParameters {
    pub climb_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementParameters {
    pub impulse_scale: f32,
    pub step_height: f32,
    pub body: BodyParameters,
    pub ground: GroundParameters,
    pub flight: FlightParameters,
    pub fluid: FluidParameters,
    pub glide: GlideParameters,
    pub terrain: TerrainParameters,
}

impl Default for MovementParameters {
    fn default() -> Self {
        crate::profile::vanilla::parameters()
    }
}
