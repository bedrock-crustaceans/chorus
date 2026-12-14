use crate::acceptance::AcceptanceParameters;
use crate::collision::Bounds;
use crate::pose::Pose;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActorSize {
    pub half_width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub breathing_height: f32,
}

impl ActorSize {
    pub fn width(&self) -> f32 {
        self.half_width * 2.0
    }

    pub fn bounds(&self) -> Bounds {
        Bounds {
            half_width: self.half_width,
            height: self.height,
        }
    }
}

impl Default for ActorSize {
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
    pub eye_height: f32,
    pub sneaking_breathing_drop: f32,
    pub compact_breathing_height: f32,
    pub step_height: f32,
    pub depenetration_floor: f32,
    pub push_towards_closest_space: bool,
}

impl BodyParameters {
    pub fn dimensions(&self, pose: Pose) -> ActorSize {
        let (height, breathing_height) = match pose {
            Pose::Standing => (self.standing_height, self.eye_height),
            Pose::Sneaking => (self.sneaking_height, self.eye_height - self.sneaking_breathing_drop),
            Pose::Compact => (self.compact_height, self.compact_breathing_height),
        };
        ActorSize {
            half_width: self.half_width,
            height,
            eye_height: self.eye_height,
            breathing_height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputParameters {
    pub impulse_scale: f32,
    pub sneak_factor: f32,
    pub analog_dead_zone: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundParameters {
    pub air_speed: f32,
    pub air_sprint_factor: f32,
    pub sprint_boost: f32,
    pub speed_effect: f32,
    pub slowness_effect: f32,
    pub reference_friction: f32,
    pub default_friction: f32,
    pub friction_probe_depth: f32,
    pub soul_speed_probe_depth: f32,
    pub soul_speed_boost: f32,
    pub soul_speed_per_level: f32,
    pub moving_threshold_sq: f32,
    pub drag: f32,
    pub vertical_drag: f32,
    pub gravity: f32,
    pub slow_falling_gravity: f32,
    pub levitation_drag: f32,
    pub levitation_rise: f32,
    pub velocity_epsilon: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpParameters {
    pub power: f32,
    pub boost_per_level: f32,
    pub prevented_factor: f32,
    pub delay: u8,
    pub sprint_impulse: f32,
    pub liquid_impulse: f32,
    pub ladder_speed: f32,
    pub scaffolding_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimbParameters {
    pub max_descent: f32,
    pub auto_climb_speed: f32,
    pub scaffolding_descent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidParameters {
    pub water_box_inset: Vec3,
    pub lava_box_inset: Vec3,
    pub water_flow_strength: f32,
    pub lava_flow_strength: f32,
    pub flow_epsilon: f32,
    pub falling_flow_drop: f32,
    pub lava_fall_scale: f32,
    pub water_drag: f32,
    pub sprint_water_drag: f32,
    pub depth_strider_drag: f32,
    pub max_depth_strider: u8,
    pub water_vertical_drag: f32,
    pub water_gravity: f32,
    pub sink_speed: f32,
    pub swim_dive_threshold: f32,
    pub swim_dive_factor: f32,
    pub swim_factor: f32,
    pub swim_flying_factor: f32,
    pub lava_drag: f32,
    pub lava_gravity: f32,
    pub climb_out_height: f32,
    pub climb_out_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightParameters {
    pub sprint_factor: f32,
    pub idle_threshold: f32,
    pub creative_idle_friction: f32,
    pub idle_friction: f32,
    pub up_gain: f32,
    pub up_slow_gain: f32,
    pub down_gain: f32,
    pub down_slow_gain: f32,
    pub vertical_drag: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlideParameters {
    pub gravity: f32,
    pub slow_falling_gravity: f32,
    pub lift: f32,
    pub look_length_scale: f32,
    pub descent_conversion: f32,
    pub climb_conversion: f32,
    pub climb_gain: f32,
    pub heading_alignment: f32,
    pub firework_push: f32,
    pub firework_target: f32,
    pub firework_blend: f32,
    pub horizontal_drag: f32,
    pub vertical_drag: f32,
    pub fall_reset_threshold: f32,
    pub creative_boost: f32,
    pub creative_boost_ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BubbleColumnPush {
    pub step: f32,
    pub limit: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockEffectParameters {
    pub weaving_slowdown: Vec3,
    pub honey_max_fall: f32,
    pub honey_slide_factor: f32,
    pub honey_slide_height: f32,
    pub honey_slide_side: f32,
    pub stand_on_base: f32,
    pub stand_on_scale: f32,
    pub stand_on_max_vertical: f32,
    pub bounce_threshold: f32,
    pub surface_drag_down: BubbleColumnPush,
    pub surface_push_up: BubbleColumnPush,
    pub inside_drag_down: BubbleColumnPush,
    pub inside_push_up: BubbleColumnPush,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionParameters {
    pub clip_epsilon: f32,
    pub max_delta: f32,
    pub sneak_edge_inset: f32,
    pub sneak_edge_probe: f32,
    pub sneak_edge_step: f32,
    pub depenetration_limit: f32,
    pub depenetrated_threshold: f32,
    pub correction_lift: f32,
    pub closest_space_push: f32,
    pub closest_space_min_length: f32,
    pub unloaded_margin: i32,
    pub unloaded_extent: f32,
    pub void_floor_drop: f32,
    pub entity_margin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementParameters {
    pub body: BodyParameters,
    pub input: InputParameters,
    pub ground: GroundParameters,
    pub jump: JumpParameters,
    pub climb: ClimbParameters,
    pub fluid: FluidParameters,
    pub flight: FlightParameters,
    pub glide: GlideParameters,
    pub blocks: BlockEffectParameters,
    pub collision: CollisionParameters,
    pub acceptance: AcceptanceParameters,
}

impl Default for MovementParameters {
    fn default() -> Self {
        crate::profile::vanilla::parameters()
    }
}
