pub mod vanilla {
    use crate::parameters::{BodyParameters, FlightParameters, FluidParameters, GlideParameters, GroundParameters, MovementParameters, TerrainParameters};
    use crate::state::MovementAttributes;

    pub const FLY_SPEED: f32 = 0.05;
    pub const VERTICAL_FLY_SPEED: f32 = 1.0;

    pub fn attributes() -> MovementAttributes {
        MovementAttributes {
            speed: 0.1,
            underwater_speed: 0.02,
            lava_speed: 0.02,
            jump_strength: 0.42,
        }
    }

    pub fn parameters() -> MovementParameters {
        MovementParameters {
            impulse_scale: 0.98,
            step_height: 0.5625,
            body: BodyParameters {
                half_width: 0.3,
                standing_height: 1.8,
                sneaking_height: 1.49,
                compact_height: 0.6,
                standing_eye_height: 1.62001,
                sneaking_eye_drop: 0.35,
                compact_eye_height: 0.2,
            },
            ground: GroundParameters {
                sprint_multiplier: 1.3,
                sneak_impulse_cap: 0.3,
                air_speed: 0.02,
                sprint_air_speed: 0.026,
                gravity: 0.08,
                vertical_drag: 0.98,
                air_drag: 0.91,
                speed_scale: 0.16277136,
                jump_delay: 10,
                sprint_jump_impulse: 0.2,
            },
            flight: FlightParameters {
                base_speed: FLY_SPEED,
                base_vertical_speed: VERTICAL_FLY_SPEED,
                sprint_factor: 2.0,
                vertical_drag: 0.6,
                up_gain: 0.15,
                up_slow_gain: 0.05,
                down_gain: 0.22,
                down_slow_gain: 0.15,
                creative_friction: 0.375,
                friction: 0.75,
                idle_threshold: 0.01,
            },
            fluid: FluidParameters {
                water_drag: 0.8,
                sprint_drag: 0.9,
                water_gravity: 0.005,
                swim_up_speed: 0.04,
                sink_speed: 0.04,
                dive_pitch_threshold: -0.2,
                dive_factor: 0.085,
                swim_factor: 0.06,
                lava_drag: 0.5,
                lava_buoyancy: 0.01,
            },
            glide: GlideParameters {
                gravity: 0.08,
                lift: 0.06,
                horizontal_drag: 0.99,
                vertical_drag: 0.98,
                descent_conversion: 0.1,
                pitch_up_conversion: 0.04,
                pitch_up_vertical_gain: 3.2,
                heading_alignment: 0.1,
            },
            terrain: TerrainParameters { climb_speed: 0.2 },
        }
    }
}
