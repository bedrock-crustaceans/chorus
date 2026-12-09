use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;
use chorus_core::math::enums::block_face::BlockFace;

pub const NOT_JOINABLE: &str = "not_joinable";

pub const CORNER_NONE: &str = "none";
pub const CORNER_INNER_LEFT: &str = "inner_left";
pub const CORNER_INNER_RIGHT: &str = "inner_right";
pub const CORNER_OUTER_LEFT: &str = "outer_left";
pub const CORNER_OUTER_RIGHT: &str = "outer_right";

#[derive(Clone, Copy, Debug)]
pub enum ShapeRule {
    Passive,
    Joins {
        sides: &'static [(BlockFace, &'static str)],
        joins: &'static [&'static str],
        full_faces: bool,
    },
    Corners {
        facing: Orientation,
        flipped: &'static str,
        corner: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct ShapeComponent {
    pub family: &'static str,
    pub open_sides: Option<Orientation>,
    pub rule: ShapeRule,
}

impl ShapeComponent {
    pub const fn passive(family: &'static str) -> Self {
        Self {
            family,
            open_sides: None,
            rule: ShapeRule::Passive,
        }
    }

    pub const fn passive_across(family: &'static str, open_sides: Orientation) -> Self {
        Self {
            family,
            open_sides: Some(open_sides),
            rule: ShapeRule::Passive,
        }
    }

    pub const fn joins(family: &'static str, sides: &'static [(BlockFace, &'static str)], joins: &'static [&'static str], full_faces: bool) -> Self {
        Self {
            family,
            open_sides: None,
            rule: ShapeRule::Joins { sides, joins, full_faces },
        }
    }

    pub const fn corners(family: &'static str, facing: Orientation, flipped: &'static str, corner: &'static str) -> Self {
        Self {
            family,
            open_sides: None,
            rule: ShapeRule::Corners { facing, flipped, corner },
        }
    }

    pub const fn derives_state(&self) -> bool {
        !matches!(self.rule, ShapeRule::Passive)
    }
}

impl BlockComponent for ShapeComponent {}
