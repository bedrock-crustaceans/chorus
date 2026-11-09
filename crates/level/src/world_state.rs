use bevy_ecs::prelude::Resource;

pub const TICKS_PER_DAY: i64 = 24000;
pub const TIME_SYNC_INTERVAL: i64 = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub fn id(self) -> i32 {
        self as i32
    }

    pub fn from_id(id: i32) -> Self {
        match id {
            0 => Self::Peaceful,
            1 => Self::Easy,
            3 => Self::Hard,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameRules {
    pub random_tick_speed: i32,
    pub keep_inventory: bool,
    pub do_mob_spawning: bool,
    pub pvp: bool,
    pub show_coordinates: bool,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            random_tick_speed: 1,
            keep_inventory: false,
            do_mob_spawning: true,
            pvp: true,
            show_coordinates: false,
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldState {
    pub time: i64,
    pub world_ticks: i64,
    pub daylight_cycle: bool,
    pub difficulty: Difficulty,
    pub default_gamemode: i32,
    pub rules: GameRules,
    pub time_sync_pending: bool,
}

impl Default for WorldState {
    fn default() -> Self {
        Self {
            time: 0,
            world_ticks: 0,
            daylight_cycle: true,
            difficulty: Difficulty::default(),
            default_gamemode: 0,
            rules: GameRules::default(),
            time_sync_pending: false,
        }
    }
}

impl WorldState {
    pub fn tick(&mut self) {
        self.world_ticks += 1;
        if self.daylight_cycle {
            self.time = (self.time + 1) % TICKS_PER_DAY;
        }
    }

    pub fn set_time(&mut self, time: i64) {
        self.time = time.rem_euclid(TICKS_PER_DAY);
        self.time_sync_pending = true;
    }

    pub fn set_daylight_cycle(&mut self, enabled: bool) {
        self.daylight_cycle = enabled;
        self.time_sync_pending = true;
    }

    pub fn is_time_sync_due(&self) -> bool {
        self.time_sync_pending || self.world_ticks % TIME_SYNC_INTERVAL == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_advances_each_tick() {
        let mut state = WorldState::default();
        state.tick();
        state.tick();
        assert_eq!(state.time, 2);
        assert_eq!(state.world_ticks, 2);
    }

    #[test]
    fn time_wraps_at_end_of_day() {
        let mut state = WorldState {
            time: TICKS_PER_DAY - 1,
            ..WorldState::default()
        };
        state.tick();
        assert_eq!(state.time, 0);
        assert_eq!(state.world_ticks, 1);
    }

    #[test]
    fn locked_cycle_keeps_time_but_counts_ticks() {
        let mut state = WorldState {
            time: 6000,
            daylight_cycle: false,
            ..WorldState::default()
        };
        state.tick();
        assert_eq!(state.time, 6000);
        assert_eq!(state.world_ticks, 1);
    }

    #[test]
    fn set_time_wraps_negative_values() {
        let mut state = WorldState::default();
        state.set_time(-1);
        assert_eq!(state.time, TICKS_PER_DAY - 1);
        assert!(state.time_sync_pending);
    }

    #[test]
    fn difficulty_ids_round_trip() {
        for difficulty in [Difficulty::Peaceful, Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            assert_eq!(Difficulty::from_id(difficulty.id()), difficulty);
        }
    }
}
