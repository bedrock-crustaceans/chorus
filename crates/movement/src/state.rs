use crate::acceptance::{ClientAcceptance, ClientMove};
use crate::collision::Aabb;
use crate::depenetration::Depenetration;
use crate::parameters::Dimensions;
use crate::pose::Pose;
use crate::sync::StatusFlags;
use glam::{IVec3, Vec2, Vec3};

#[derive(Clone, Copy, Debug, Default)]
pub struct InputFlags {
    pub jumping: bool,
    pub jump_held: bool,
    pub sneaking: bool,
    pub sneak_down: bool,
    pub descend_block: bool,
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
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub up_left: bool,
    pub up_right: bool,
    pub down_left: bool,
    pub down_right: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MovementInput {
    pub eye_position: Vec3,
    pub rotation: Vec2,
    pub move_vector: Vec2,
    pub analog_move_vector: Vec2,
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovementEffects {
    pub speed: Option<u8>,
    pub slowness: Option<u8>,
    pub jump_boost: Option<u8>,
    pub levitation: Option<u8>,
    pub slow_falling: bool,
    pub weaving: bool,
    pub depth_strider: u8,
    pub soul_speed: u8,
    pub walks_on_powder_snow: bool,
    pub item_use_slowdown: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Driver {
    #[default]
    Player,
    Mob {
        speed: f32,
        air_speed: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TravelType {
    Flying,
    Water,
    Lava,
    Glide,
    Ground,
    #[default]
    Air,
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
    pub vertical_collision: bool,
    pub no_clip: bool,
    pub gliding: bool,
    pub glide_ticks: u32,
    pub swimming: bool,
    pub crawling: bool,
    pub was_in_water: bool,
    pub head_in_water: bool,
    pub auto_climbing: bool,
    pub slowdown: Vec3,
    pub fall_distance: f32,
    pub firework_boost_ticks: u32,
    pub pose: Pose,
    pub dimensions: Dimensions,
    pub attributes: MovementAttributes,
    pub effects: MovementEffects,
    pub soul_speed_boost: Option<f32>,
    pub acceptance: ClientAcceptance,
    pub client_move: Option<ClientMove>,
    pub knockback: Option<Vec3>,
    pub travel: TravelType,
    pub driver: Driver,
    pub depenetration: Depenetration,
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
            vertical_collision: false,
            no_clip: false,
            gliding: false,
            glide_ticks: 0,
            swimming: false,
            crawling: false,
            was_in_water: false,
            head_in_water: false,
            auto_climbing: false,
            slowdown: Vec3::ZERO,
            fall_distance: 0.0,
            firework_boost_ticks: 0,
            pose: Pose::Standing,
            dimensions: Dimensions::default(),
            attributes: MovementAttributes::default(),
            effects: MovementEffects::default(),
            soul_speed_boost: None,
            acceptance: ClientAcceptance::default(),
            client_move: None,
            knockback: None,
            travel: TravelType::Air,
            driver: Driver::Player,
            depenetration: Depenetration::default(),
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
    pub phases: StepPhases,
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Vec2,
    pub on_ground: bool,
    pub teleported: bool,
    pub pose: Pose,
    pub medium: MovementMedium,
    pub landing: Option<Landing>,
    pub soul_speed_used: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepPhases {
    pub travel: TravelType,
    pub start: Vec3,
    pub after_input: Vec3,
    pub after_pre_move: Vec3,
    pub requested: Vec3,
    pub moved: Vec3,
    pub after_collision: Vec3,
    pub after_post_move: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub distance: f32,
    pub block: Option<IVec3>,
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

    pub fn aabb(&self) -> Aabb {
        Aabb::at_feet(self.position, self.dimensions.bounds())
    }

    pub fn eye_position(&self) -> Vec3 {
        self.position + Vec3::new(0.0, self.dimensions.eye_height, 0.0)
    }

    pub fn feet_from_eye(&self, eye: Vec3) -> Vec3 {
        eye - Vec3::new(0.0, self.dimensions.eye_height, 0.0)
    }

    pub fn medium(&self) -> MovementMedium {
        if self.no_clip {
            return MovementMedium::NoClip;
        }
        match self.travel {
            TravelType::Flying => MovementMedium::Flight,
            TravelType::Water => MovementMedium::Water,
            TravelType::Lava => MovementMedium::Lava,
            TravelType::Glide => MovementMedium::Glide,
            TravelType::Ground | TravelType::Air => MovementMedium::Ground,
        }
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
        if !self.may_fly {
            self.flying = false;
        } else if flags.start_flying || flags.stop_flying {
            self.fall_distance = 0.0;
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
    }

    pub fn apply_ability_requests(&mut self, flags: &InputFlags) {
        if !self.may_fly {
            return;
        }
        if flags.start_flying {
            self.flying = true;
        }
        if flags.stop_flying {
            self.flying = false;
        }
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

    #[test]
    fn flight_toggles_wait_for_the_ability_request() {
        let start = InputFlags {
            start_flying: true,
            ..InputFlags::default()
        };
        let mut state = MovementState {
            may_fly: true,
            fall_distance: 3.0,
            ..MovementState::default()
        };
        state.apply_flags(&start);
        assert!(!state.flying);
        assert_eq!(state.fall_distance, 0.0);
        state.apply_ability_requests(&start);
        assert!(state.flying);
    }
}
