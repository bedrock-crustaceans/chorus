pub mod vanilla {
    use crate::acceptance::{AcceptanceConfig, AcceptanceParameters};
    use crate::parameters::{
        BlockEffectParameters, BodyParameters, BubbleColumnPush, ClimbParameters, CollisionParameters, FlightParameters, FluidParameters, GlideParameters, GroundParameters, InputParameters,
        JumpParameters, MovementParameters,
    };
    use crate::state::MovementAttributes;
    use glam::Vec3;

    pub const FLY_SPEED: f32 = 0.05;
    pub const VERTICAL_FLY_SPEED: f32 = 1.0;
    pub const MOB_AIR_SPEED: f32 = 0.02;
    pub const MOB_WATER_GRAVITY: f32 = 0.02;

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
            body: BodyParameters {
                half_width: 0.3,
                standing_height: 1.8,
                sneaking_height: 1.49,
                compact_height: 0.6,
                eye_height: 1.62001,
                sneaking_breathing_drop: 0.35,
                compact_breathing_height: 0.4,
                step_height: 0.5625,
                depenetration_floor: 0.01,
                push_towards_closest_space: true,
            },
            input: InputParameters {
                impulse_scale: 0.98,
                sneak_factor: 0.3,
                analog_dead_zone: 1e-4,
            },
            ground: GroundParameters {
                air_speed: 0.02,
                air_sprint_factor: 1.3,
                sprint_boost: 0.3,
                speed_effect: 0.2,
                slowness_effect: -0.15,
                reference_friction: 0.546_000_06,
                default_friction: 0.6,
                friction_probe_depth: 0.1,
                soul_speed_probe_depth: 0.2,
                soul_speed_boost: 0.03,
                soul_speed_per_level: 0.35,
                moving_threshold_sq: 0.001,
                drag: 0.91,
                vertical_drag: 0.98,
                gravity: 0.08,
                slow_falling_gravity: 0.01,
                levitation_drag: 0.8,
                levitation_rise: 0.01,
                velocity_epsilon: f32::EPSILON,
            },
            jump: JumpParameters {
                power: 0.42,
                boost_per_level: 0.1,
                prevented_factor: 0.6,
                delay: 10,
                sprint_impulse: 0.2,
                liquid_impulse: 0.04,
                ladder_speed: 0.2,
                scaffolding_speed: 0.15,
            },
            climb: ClimbParameters {
                max_descent: 0.2,
                auto_climb_speed: 0.2,
                scaffolding_descent: 0.15,
            },
            fluid: FluidParameters {
                water_box_inset: Vec3::new(0.001, 0.401, 0.001),
                lava_box_inset: Vec3::new(0.1, 0.4, 0.1),
                water_flow_strength: 0.014,
                lava_flow_strength: 0.0035,
                flow_epsilon: 1e-4,
                falling_flow_drop: 6.0,
                lava_fall_scale: 0.5,
                water_drag: 0.8,
                sprint_water_drag: 0.9,
                depth_strider_drag: 0.546,
                max_depth_strider: 3,
                water_vertical_drag: 0.8,
                water_gravity: 0.005,
                sink_speed: 0.04,
                swim_dive_threshold: -0.2,
                swim_dive_factor: 0.085,
                swim_factor: 0.06,
                swim_flying_factor: 1.3,
                lava_drag: 0.5,
                lava_gravity: 0.02,
                climb_out_height: 0.6,
                climb_out_speed: 0.3,
            },
            flight: FlightParameters {
                sprint_factor: 2.0,
                idle_threshold: 0.01,
                creative_idle_friction: 0.375,
                idle_friction: 0.75,
                up_gain: 0.15,
                up_slow_gain: 0.05,
                down_gain: 0.22,
                down_slow_gain: 0.15,
                vertical_drag: 0.6,
            },
            glide: GlideParameters {
                gravity: 0.08,
                slow_falling_gravity: 0.01,
                lift: 0.75,
                look_length_scale: 0.4,
                descent_conversion: 0.1,
                climb_conversion: 0.04,
                climb_gain: 3.2,
                heading_alignment: 0.1,
                firework_push: 0.1,
                firework_target: 1.5,
                firework_blend: 0.5,
                horizontal_drag: 0.99,
                vertical_drag: 0.98,
                fall_reset_threshold: -0.5,
                creative_boost: 0.1,
                creative_boost_ticks: 10,
            },
            blocks: BlockEffectParameters {
                weaving_slowdown: Vec3::new(0.5, 0.25, 0.5),
                honey_max_fall: 0.12,
                honey_slide_factor: 0.4,
                honey_slide_height: 0.9375,
                honey_slide_side: 0.43125,
                stand_on_base: 0.4,
                stand_on_scale: 0.2,
                stand_on_max_vertical: 0.1,
                bounce_threshold: 0.080_000_12,
                surface_drag_down: BubbleColumnPush { step: -0.03, limit: -0.9 },
                surface_push_up: BubbleColumnPush { step: 0.1, limit: 1.8 },
                inside_drag_down: BubbleColumnPush { step: -0.03, limit: -0.3 },
                inside_push_up: BubbleColumnPush { step: 0.06, limit: 0.7 },
            },
            collision: CollisionParameters {
                clip_epsilon: 1e-6,
                max_delta: 16.0,
                sneak_edge_inset: 0.025,
                sneak_edge_probe: 1.01,
                sneak_edge_step: 0.05,
                depenetration_limit: 1.0,
                depenetrated_threshold: 1e-6,
                correction_lift: 0.05,
                closest_space_push: 0.1,
                closest_space_min_length: 1e-4,
                unloaded_margin: 8,
                unloaded_extent: 100000.0,
                void_floor_drop: 40.0,
                entity_margin: 0.25,
            },
            acceptance: AcceptanceParameters {
                strict: AcceptanceConfig {
                    refill: 0.035,
                    max_budget: 0.5,
                    vertical_cap: 0.43,
                    horizontal_cap: 0.1,
                    dead_zone: 0.05,
                    collide_horizontally: true,
                    collide_vertically: true,
                    refill_when_accepting: true,
                },
                permissive: AcceptanceConfig {
                    refill: 0.1,
                    max_budget: 1.0,
                    vertical_cap: 1.0,
                    horizontal_cap: 0.75,
                    dead_zone: 0.05,
                    collide_horizontally: false,
                    collide_vertically: true,
                    refill_when_accepting: true,
                },
                server_motion_cooldown: 20,
                snap_epsilon: 1e-4,
            },
        }
    }

    pub fn mob_parameters() -> MovementParameters {
        let mut parameters = parameters();
        parameters.fluid.water_gravity = MOB_WATER_GRAVITY;
        parameters.body.depenetration_floor = 0.0;
        parameters.body.push_towards_closest_space = false;
        parameters
    }
}
