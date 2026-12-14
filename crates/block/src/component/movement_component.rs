use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq)]
pub struct MovementComponent {
    pub prevents_jumping: bool,
    pub jump_check_below: bool,
    pub stand_on_slowdown: bool,
    pub side_slide: bool,
    pub hoverable: bool,
    pub ascendable: bool,
    pub climbable_with_powder_snow_gear: bool,
    pub ground_speed_friction_scale: f32,
    pub soul_speed_surface: bool,
    pub bubble_column_drag_state: Option<CowArc<'static, str>>,
    pub piston_launch: bool,
}

impl MovementComponent {
    pub const DEFAULT: Self = Self {
        prevents_jumping: false,
        jump_check_below: false,
        stand_on_slowdown: false,
        side_slide: false,
        hoverable: false,
        ascendable: false,
        climbable_with_powder_snow_gear: false,
        ground_speed_friction_scale: 1.0,
        soul_speed_surface: false,
        bubble_column_drag_state: None,
        piston_launch: false,
    };
}

impl BlockComponent for MovementComponent {}
