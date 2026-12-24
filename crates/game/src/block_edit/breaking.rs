use super::limits::BreakBudget;
use crate::block::BlockId;
use bevy_ecs::prelude::Component;
use glam::{IVec3, Vec3};

const FX_INTERVAL_TICKS: u32 = 5;
const MAX_PLAYER_DISTANCE: f32 = 16.0;
const HARVEST_DIVISOR: f32 = 30.;
const NO_HARVEST_DIVISOR: f32 = 100.;
const FINISH_TOLERANCE_TICKS: f32 = 3.;

pub enum BreakTick {
    Continue { fx: bool },
    Complete,
    Stop,
}

/// How long the server expects a break to take, with the tool and effects the player had when it started. Zero ticks in creative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakTiming {
    pub expected_ticks: u32,
    pub creative: bool,
}

impl BreakTiming {
    pub fn new(speed: f32, creative: bool) -> Self {
        Self {
            expected_ticks: break_ticks(speed).filter(|_| !creative).unwrap_or_default(),
            creative,
        }
    }
}

#[derive(Component, Default)]
pub struct BlockBreaking {
    pub current: Option<BlockBreakHandler>,
    pub budget: BreakBudget,
}

pub struct BlockBreakHandler {
    position: IVec3,
    face: i32,
    block_id: BlockId,
    speed: f32,
    progress: f32,
    fx_ticker: u32,
}

impl BlockBreakHandler {
    pub fn new(position: IVec3, face: i32, block_id: BlockId, speed: f32) -> Self {
        Self {
            position,
            face,
            block_id,
            speed,
            progress: 0.,
            fx_ticker: 0,
        }
    }

    pub fn position(&self) -> IVec3 {
        self.position
    }

    pub fn face(&self) -> i32 {
        self.face
    }

    pub fn block_id(&self) -> BlockId {
        self.block_id
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_face(&mut self, face: i32) {
        self.face = face;
    }

    pub fn targets(&self, position: IVec3) -> bool {
        self.position == position
    }

    pub fn is_complete(&self) -> bool {
        self.progress + self.speed * FINISH_TOLERANCE_TICKS >= 1.
    }

    pub fn update(&mut self, player_position: Vec3) -> BreakTick {
        let center = self.position.as_vec3() + Vec3::splat(0.5);
        if player_position.distance_squared(center) > MAX_PLAYER_DISTANCE * MAX_PLAYER_DISTANCE {
            return BreakTick::Stop;
        }

        if self.progress >= 1. {
            return BreakTick::Complete;
        }
        self.progress += self.speed;

        let fx = self.fx_ticker.is_multiple_of(FX_INTERVAL_TICKS);
        self.fx_ticker += 1;

        BreakTick::Continue { fx }
    }
}

pub fn break_speed(hardness: f32, tool_speed: f32, can_harvest: bool) -> f32 {
    if hardness < 0. {
        return 0.;
    }
    if hardness == 0. {
        return 1.;
    }

    let divisor = if can_harvest { HARVEST_DIVISOR } else { NO_HARVEST_DIVISOR };
    (tool_speed / hardness / divisor).min(1.)
}

pub fn break_ticks(speed: f32) -> Option<u32> {
    (speed > 0.).then(|| (1. / speed).ceil() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticked(speed: f32, ticks: u32) -> BlockBreakHandler {
        let mut handler = BlockBreakHandler::new(IVec3::ZERO, 1, BlockId(1), speed);
        for _ in 0..ticks {
            handler.update(Vec3::ZERO);
        }
        handler
    }

    #[test]
    fn a_break_is_complete_only_near_its_break_time() {
        let speed = break_speed(0.5, 1., true);
        assert!(!ticked(speed, 0).is_complete());
        assert!(!ticked(speed, 10).is_complete());
        assert!(ticked(speed, 13).is_complete());
        assert!(ticked(speed, 40).is_complete());
    }

    #[test]
    fn an_instant_block_is_complete_without_ticking() {
        assert!(ticked(break_speed(0., 1., true), 0).is_complete());
    }

    #[test]
    fn hand_break_matches_vanilla_dirt() {
        assert_eq!(break_ticks(break_speed(0.5, 1., true)), Some(15));
    }

    #[test]
    fn tools_shorten_the_break() {
        let by_hand = break_ticks(break_speed(0.5, 1., true)).unwrap();
        let wooden = break_ticks(break_speed(0.5, 2., true)).unwrap();
        let diamond = break_ticks(break_speed(0.5, 8., true)).unwrap();
        assert!(diamond < wooden && wooden < by_hand);
        assert_eq!(diamond, 2);
    }

    #[test]
    fn missing_tool_is_slower() {
        assert_eq!(break_ticks(break_speed(1.5, 1., false)), Some(150));
        assert_eq!(break_ticks(break_speed(1.5, 6., true)), Some(8));
    }

    #[test]
    fn instant_and_unbreakable() {
        assert_eq!(break_ticks(break_speed(0., 1., true)), Some(1));
        assert_eq!(break_ticks(break_speed(-1., 8., true)), None);
        assert_eq!(break_ticks(break_speed(0.5, 100., true)), Some(1));
    }
}
