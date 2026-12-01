use crate::parameters::Dimensions;
use crate::pose::Pose;
use crate::sync::StatusFlags;
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug, Default)]
pub struct InputFlags {
    pub jumping: bool,
    pub jump_held: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub start_sprinting: bool,
    pub stop_sprinting: bool,
    pub start_sneaking: bool,
    pub stop_sneaking: bool,
    pub start_flying: bool,
    pub stop_flying: bool,
    pub ascend: bool,
    pub ascend_slow: bool,
    pub descend: bool,
    pub descend_slow: bool,
    pub start_gliding: bool,
    pub stop_gliding: bool,
    pub start_swimming: bool,
    pub stop_swimming: bool,
    pub start_crawling: bool,
    pub stop_crawling: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MovementInput {
    pub eye_position: Vec3,
    pub rotation: Vec2,
    pub move_vector: Vec2,
    pub delta: Vec3,
    pub tick: u64,
    pub flags: InputFlags,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementAttributes {
    pub speed: f32,
    pub underwater_speed: f32,
    pub lava_speed: f32,
    pub jump_strength: f32,
}

impl Default for MovementAttributes {
    fn default() -> Self {
        crate::profile::vanilla::attributes()
    }
}

#[derive(Clone, Debug)]
pub struct MovementState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Vec2,
    pub on_ground: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    pub jump_delay: u8,
    pub flying: bool,
    pub may_fly: bool,
    pub fly_speed: f32,
    pub vertical_fly_speed: f32,
    pub creative: bool,
    pub horizontal_collision: bool,
    pub no_clip: bool,
    pub gliding: bool,
    pub swimming: bool,
    pub crawling: bool,
    pub pose: Pose,
    pub dimensions: Dimensions,
    pub attributes: MovementAttributes,
    pub knockback: Option<Vec3>,
}

impl Default for MovementState {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            rotation: Vec2::ZERO,
            on_ground: false,
            sprinting: false,
            sneaking: false,
            jump_delay: 0,
            flying: false,
            may_fly: false,
            fly_speed: crate::profile::vanilla::FLY_SPEED,
            vertical_fly_speed: crate::profile::vanilla::VERTICAL_FLY_SPEED,
            creative: false,
            horizontal_collision: false,
            no_clip: false,
            gliding: false,
            swimming: false,
            crawling: false,
            pose: Pose::Standing,
            dimensions: Dimensions::default(),
            attributes: MovementAttributes::default(),
            knockback: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementMedium {
    Ground,
    Flight,
    NoClip,
    Water,
    Lava,
    Glide,
}

#[derive(Clone, Copy, Debug)]
pub struct MovementOutput {
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Vec2,
    pub on_ground: bool,
    pub teleported: bool,
    pub pose: Pose,
    pub medium: MovementMedium,
}

impl MovementState {
    pub fn status(&self) -> StatusFlags {
        StatusFlags {
            sneaking: self.sneaking,
            sprinting: self.sprinting,
            gliding: self.gliding,
            swimming: self.swimming,
            crawling: self.crawling,
        }
    }

    pub fn eye_position(&self) -> Vec3 {
        self.position + Vec3::new(0.0, self.dimensions.eye_height, 0.0)
    }

    pub fn feet_from_eye(&self, eye: Vec3) -> Vec3 {
        eye - Vec3::new(0.0, self.dimensions.eye_height, 0.0)
    }

    pub fn apply_flags(&mut self, flags: &InputFlags) {
        if flags.start_sprinting {
            self.sprinting = true;
        }
        if flags.stop_sprinting {
            self.sprinting = false;
        }
        if flags.start_sneaking {
            self.sneaking = true;
        }
        if flags.stop_sneaking {
            self.sneaking = false;
        }
        if self.may_fly {
            if flags.start_flying {
                self.flying = true;
            }
            if flags.stop_flying {
                self.flying = false;
            }
        } else {
            self.flying = false;
        }
        if flags.start_gliding && !self.on_ground {
            self.gliding = true;
        }
        if flags.stop_gliding {
            self.gliding = false;
        }
        if flags.start_swimming {
            self.swimming = true;
        }
        if flags.stop_swimming {
            self.swimming = false;
        }
        if flags.start_crawling {
            self.crawling = true;
        }
        if flags.stop_crawling {
            self.crawling = false;
        }
        self.jump_delay = self.jump_delay.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gliding_only_starts_off_the_ground() {
        let start = InputFlags {
            start_gliding: true,
            ..InputFlags::default()
        };
        let mut state = MovementState {
            on_ground: true,
            ..MovementState::default()
        };

        state.apply_flags(&start);
        assert!(!state.gliding);

        state.on_ground = false;
        state.apply_flags(&start);
        assert!(state.gliding);
    }
}
