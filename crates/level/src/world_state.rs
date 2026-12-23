use bevy_ecs::prelude::Component;
use rand::{Rng, RngExt};
use std::ops::Range;

pub const TICKS_PER_DAY: i64 = 24000;
pub const TIME_SYNC_INTERVAL: i64 = 400;
pub const WEATHER_LEVEL_STEP: f32 = 0.01;
pub const MAX_WEATHER_DURATION: i32 = 1_000_000;

const CLEAR_DURATION: Range<i32> = 12000..180000;
const RAIN_DURATION: Range<i32> = 12000..24000;
const THUNDER_DURATION: Range<i32> = 3600..15600;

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

    pub fn from_alias(alias: &str) -> Option<Self> {
        match alias.to_ascii_lowercase().as_str() {
            "peaceful" | "p" | "0" => Some(Self::Peaceful),
            "easy" | "e" | "1" => Some(Self::Easy),
            "normal" | "n" | "2" => Some(Self::Normal),
            "hard" | "h" | "3" => Some(Self::Hard),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Peaceful => "Peaceful",
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
        }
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
    pub do_mob_loot: bool,
    pub pvp: bool,
    pub show_coordinates: bool,
    pub show_tags: bool,
    pub do_weather_cycle: bool,
    pub natural_regeneration: bool,
    pub recipes_unlock: bool,
    pub players_sleeping_percentage: i32,
    pub respawn_blocks_explode: bool,
    pub locator_bar: bool,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            random_tick_speed: 1,
            keep_inventory: false,
            do_mob_spawning: true,
            do_mob_loot: true,
            pvp: true,
            show_coordinates: false,
            show_tags: true,
            do_weather_cycle: true,
            natural_regeneration: true,
            recipes_unlock: true,
            players_sleeping_percentage: 100,
            respawn_blocks_explode: true,
            locator_bar: true,
        }
    }
}

pub const RULE_NAMES: [&str; 14] = [
    "dodaylightcycle",
    "randomtickspeed",
    "keepinventory",
    "domobspawning",
    "domobloot",
    "pvp",
    "showcoordinates",
    "showtags",
    "doweathercycle",
    "naturalregeneration",
    "recipesunlock",
    "playerssleepingpercentage",
    "respawnblocksexplode",
    "locatorbar",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleValue {
    Bool(bool),
    Int(i32),
}

impl std::fmt::Display for RuleValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::Int(value) => write!(formatter, "{value}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleError {
    Unknown,
    ExpectedBool,
    ExpectedInt,
}

fn parse_bool(raw: &str) -> Result<bool, RuleError> {
    match raw.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(RuleError::ExpectedBool),
    }
}

fn parse_count(raw: &str) -> Result<i32, RuleError> {
    raw.parse::<i32>().ok().filter(|value| *value >= 0).ok_or(RuleError::ExpectedInt)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Clear,
    Rain,
    Thunder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub rain_level: f32,
    pub rain_time: i32,
    pub lightning_level: f32,
    pub lightning_time: i32,
    raining: bool,
    thundering: bool,
}

fn count_down(time: &mut i32, active: &mut bool, active_duration: Range<i32>, idle_duration: Range<i32>, rng: &mut impl Rng) {
    if *time > 0 {
        *time -= 1;
        if *time == 0 {
            *active = !*active;
        }
    } else {
        *time = rng.random_range(if *active { active_duration } else { idle_duration });
    }
}

fn approach(level: &mut f32, active: bool) {
    let target = if active { 1.0 } else { 0.0 };
    *level = if (target - *level).abs() <= WEATHER_LEVEL_STEP {
        target
    } else if *level < target {
        *level + WEATHER_LEVEL_STEP
    } else {
        *level - WEATHER_LEVEL_STEP
    };
}

impl Weather {
    pub fn from_saved(rain_level: f32, rain_time: i32, lightning_level: f32, lightning_time: i32) -> Self {
        let rain_level = rain_level.clamp(0.0, 1.0);
        let lightning_level = lightning_level.clamp(0.0, 1.0);
        Self {
            rain_level,
            rain_time,
            lightning_level,
            lightning_time,
            raining: rain_level > 0.0,
            thundering: lightning_level > 0.0,
        }
    }

    pub fn is_raining(&self) -> bool {
        self.raining
    }

    pub fn is_thundering(&self) -> bool {
        self.thundering
    }

    pub fn tick(&mut self, cycle: bool, rng: &mut impl Rng) {
        if cycle {
            count_down(&mut self.rain_time, &mut self.raining, RAIN_DURATION, CLEAR_DURATION, rng);
            count_down(&mut self.lightning_time, &mut self.thundering, THUNDER_DURATION, CLEAR_DURATION, rng);
            self.thundering &= self.raining;
        }
        approach(&mut self.rain_level, self.raining);
        approach(&mut self.lightning_level, self.thundering);
    }

    pub fn set(&mut self, kind: WeatherKind, duration: Option<i32>, rng: &mut impl Rng) {
        let (raining, thundering, default) = match kind {
            WeatherKind::Clear => (false, false, CLEAR_DURATION),
            WeatherKind::Rain => (true, false, RAIN_DURATION),
            WeatherKind::Thunder => (true, true, THUNDER_DURATION),
        };
        let duration = duration.unwrap_or_else(|| rng.random_range(default)).clamp(1, MAX_WEATHER_DURATION);
        self.raining = raining;
        self.thundering = thundering;
        self.rain_time = duration;
        self.lightning_time = duration;
    }

    pub fn is_active(&self) -> bool {
        self.raining || self.thundering || self.rain_level > 0.0 || self.lightning_level > 0.0
    }

    pub fn stop(&mut self, rng: &mut impl Rng) {
        self.raining = false;
        self.thundering = false;
        self.rain_level = 0.0;
        self.lightning_level = 0.0;
        self.lightning_time = rng.random_range(CLEAR_DURATION);
        self.rain_time = rng.random_range(CLEAR_DURATION);
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct WorldState {
    pub time: i64,
    pub world_ticks: i64,
    pub daylight_cycle: bool,
    pub difficulty: Difficulty,
    pub default_gamemode: i32,
    pub rules: GameRules,
    pub time_sync_pending: bool,
    pub weather: Weather,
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
            weather: Weather::default(),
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

    pub fn tick_weather(&mut self, rng: &mut impl Rng) {
        self.weather.tick(self.rules.do_weather_cycle, rng);
    }

    pub fn set_time(&mut self, time: i64) {
        self.time = time.rem_euclid(TICKS_PER_DAY);
        self.time_sync_pending = true;
    }

    pub fn set_daylight_cycle(&mut self, enabled: bool) {
        self.daylight_cycle = enabled;
        self.time_sync_pending = true;
    }

    pub fn rule(&self, name: &str) -> Option<RuleValue> {
        Some(match name {
            "dodaylightcycle" => RuleValue::Bool(self.daylight_cycle),
            "randomtickspeed" => RuleValue::Int(self.rules.random_tick_speed),
            "keepinventory" => RuleValue::Bool(self.rules.keep_inventory),
            "domobspawning" => RuleValue::Bool(self.rules.do_mob_spawning),
            "domobloot" => RuleValue::Bool(self.rules.do_mob_loot),
            "pvp" => RuleValue::Bool(self.rules.pvp),
            "showcoordinates" => RuleValue::Bool(self.rules.show_coordinates),
            "showtags" => RuleValue::Bool(self.rules.show_tags),
            "doweathercycle" => RuleValue::Bool(self.rules.do_weather_cycle),
            "naturalregeneration" => RuleValue::Bool(self.rules.natural_regeneration),
            "recipesunlock" => RuleValue::Bool(self.rules.recipes_unlock),
            "playerssleepingpercentage" => RuleValue::Int(self.rules.players_sleeping_percentage),
            "respawnblocksexplode" => RuleValue::Bool(self.rules.respawn_blocks_explode),
            "locatorbar" => RuleValue::Bool(self.rules.locator_bar),
            _ => return None,
        })
    }

    pub fn rule_list(&self) -> Vec<(&'static str, RuleValue)> {
        RULE_NAMES.iter().filter_map(|name| self.rule(name).map(|value| (*name, value))).collect()
    }

    pub fn set_rule(&mut self, name: &str, raw: &str) -> Result<RuleValue, RuleError> {
        match name {
            "dodaylightcycle" => self.set_daylight_cycle(parse_bool(raw)?),
            "randomtickspeed" => self.rules.random_tick_speed = parse_count(raw)?,
            "keepinventory" => self.rules.keep_inventory = parse_bool(raw)?,
            "domobspawning" => self.rules.do_mob_spawning = parse_bool(raw)?,
            "domobloot" => self.rules.do_mob_loot = parse_bool(raw)?,
            "pvp" => self.rules.pvp = parse_bool(raw)?,
            "showcoordinates" => self.rules.show_coordinates = parse_bool(raw)?,
            "showtags" => self.rules.show_tags = parse_bool(raw)?,
            "doweathercycle" => self.rules.do_weather_cycle = parse_bool(raw)?,
            "naturalregeneration" => self.rules.natural_regeneration = parse_bool(raw)?,
            "recipesunlock" => self.rules.recipes_unlock = parse_bool(raw)?,
            "playerssleepingpercentage" => self.rules.players_sleeping_percentage = parse_count(raw)?,
            "respawnblocksexplode" => self.rules.respawn_blocks_explode = parse_bool(raw)?,
            "locatorbar" => self.rules.locator_bar = parse_bool(raw)?,
            _ => return Err(RuleError::Unknown),
        }
        self.rule(name).ok_or(RuleError::Unknown)
    }

    pub fn is_time_sync_due(&self) -> bool {
        self.time_sync_pending || self.world_ticks % TIME_SYNC_INTERVAL == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn time_advances_each_tick() {
        let mut state = WorldState::default();
        state.tick();
        state.tick();
        assert_eq!(state.time, 2);
        assert_eq!(state.world_ticks, 2);
    }

    #[test]
    fn thunder_never_starts_without_rain() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut weather = Weather {
            lightning_time: 1,
            ..Weather::default()
        };
        weather.tick(true, &mut rng);
        assert!(!weather.is_thundering());
        assert_eq!(weather.lightning_level, 0.0);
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

    fn rng() -> StdRng {
        StdRng::seed_from_u64(7)
    }

    fn run_until_flip(weather: &mut Weather, rng: &mut StdRng, limit: i32) -> i32 {
        let before = weather.is_raining();
        for tick in 1..=limit {
            weather.tick(true, rng);
            if weather.is_raining() != before {
                return tick;
            }
        }
        panic!("weather never flipped");
    }

    #[test]
    fn first_tick_picks_a_clear_duration() {
        let mut weather = Weather::default();
        weather.tick(true, &mut rng());
        assert!(CLEAR_DURATION.contains(&weather.rain_time));
        assert!(CLEAR_DURATION.contains(&weather.lightning_time));
        assert!(!weather.is_raining());
    }

    #[test]
    fn stopping_a_storm_clears_it_at_once_and_schedules_clear_skies() {
        let mut rng = rng();
        let mut weather = Weather::from_saved(1.0, 500, 0.6, 500);
        assert!(weather.is_active());
        weather.stop(&mut rng);
        assert!(!weather.is_active());
        assert!(CLEAR_DURATION.contains(&weather.rain_time));
        assert!(CLEAR_DURATION.contains(&weather.lightning_time));
    }

    #[test]
    fn cycle_alternates_between_clear_and_rain_with_vanilla_durations() {
        let mut rng = rng();
        let mut weather = Weather::default();
        weather.tick(true, &mut rng);
        let clear = weather.rain_time;
        let flipped = run_until_flip(&mut weather, &mut rng, clear);
        assert_eq!(flipped, clear);
        assert!(weather.is_raining());

        weather.tick(true, &mut rng);
        assert!(RAIN_DURATION.contains(&weather.rain_time));
        let rain = weather.rain_time;
        run_until_flip(&mut weather, &mut rng, rain);
        assert!(!weather.is_raining());
    }

    #[test]
    fn disabled_cycle_freezes_timers_but_levels_still_fade() {
        let mut rng = rng();
        let mut weather = Weather::default();
        weather.set(WeatherKind::Rain, Some(100), &mut rng);
        for _ in 0..10 {
            weather.tick(false, &mut rng);
        }
        assert_eq!(weather.rain_time, 100);
        assert!((weather.rain_level - 0.1).abs() < 1e-4);
    }

    #[test]
    fn levels_approach_the_target_by_one_hundredth_per_tick() {
        let mut rng = rng();
        let mut weather = Weather::default();
        weather.set(WeatherKind::Thunder, Some(5000), &mut rng);
        weather.tick(true, &mut rng);
        assert!((weather.rain_level - WEATHER_LEVEL_STEP).abs() < 1e-6);
        for _ in 0..200 {
            weather.tick(true, &mut rng);
        }
        assert_eq!(weather.rain_level, 1.0);
        assert_eq!(weather.lightning_level, 1.0);

        weather.set(WeatherKind::Clear, Some(5000), &mut rng);
        for _ in 0..101 {
            weather.tick(true, &mut rng);
        }
        assert_eq!(weather.rain_level, 0.0);
        assert_eq!(weather.lightning_level, 0.0);
    }

    #[test]
    fn set_applies_the_requested_kind_and_duration() {
        let mut rng = rng();
        let mut weather = Weather::default();
        weather.set(WeatherKind::Rain, Some(300), &mut rng);
        assert!(weather.is_raining() && !weather.is_thundering());
        assert_eq!((weather.rain_time, weather.lightning_time), (300, 300));
        weather.set(WeatherKind::Thunder, None, &mut rng);
        assert!(weather.is_raining() && weather.is_thundering());
        assert!(THUNDER_DURATION.contains(&weather.rain_time));
        weather.set(WeatherKind::Clear, None, &mut rng);
        assert!(!weather.is_raining() && !weather.is_thundering());
        assert!(CLEAR_DURATION.contains(&weather.rain_time));
    }

    #[test]
    fn saved_weather_resumes_in_the_saved_phase() {
        let weather = Weather::from_saved(1.0, 500, 0.0, 900);
        assert!(weather.is_raining() && !weather.is_thundering());
        let weather = Weather::from_saved(5.0, 1, -1.0, 1);
        assert_eq!((weather.rain_level, weather.lightning_level), (1.0, 0.0));
    }

    #[test]
    fn rule_list_covers_every_name_in_order() {
        let names: Vec<&str> = WorldState::default().rule_list().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, RULE_NAMES);
    }

    #[test]
    fn rules_are_set_from_text_and_read_back() {
        let mut state = WorldState::default();
        assert_eq!(state.set_rule("keepinventory", "true"), Ok(RuleValue::Bool(true)));
        assert_eq!(state.set_rule("pvp", "FALSE"), Ok(RuleValue::Bool(false)));
        assert_eq!(state.set_rule("randomtickspeed", "12"), Ok(RuleValue::Int(12)));
        assert!(state.rules.keep_inventory && !state.rules.pvp);
        assert_eq!(state.rules.random_tick_speed, 12);
        assert_eq!(state.rule("randomtickspeed"), Some(RuleValue::Int(12)));
    }

    #[test]
    fn recipes_unlock_is_on_by_default_and_can_be_switched() {
        let mut state = WorldState::default();
        assert_eq!(state.rule("recipesunlock"), Some(RuleValue::Bool(true)));
        assert_eq!(state.set_rule("recipesunlock", "false"), Ok(RuleValue::Bool(false)));
        assert!(!state.rules.recipes_unlock);
    }

    #[test]
    fn respawn_blocks_explode_by_default_and_can_be_switched_off() {
        let mut state = WorldState::default();
        assert_eq!(state.rule("respawnblocksexplode"), Some(RuleValue::Bool(true)));
        assert_eq!(state.set_rule("respawnblocksexplode", "false"), Ok(RuleValue::Bool(false)));
        assert!(!state.rules.respawn_blocks_explode);
    }

    #[test]
    fn locator_bar_is_on_by_default_and_can_be_switched_off() {
        let mut state = WorldState::default();
        assert_eq!(state.rule("locatorbar"), Some(RuleValue::Bool(true)));
        assert_eq!(state.set_rule("locatorbar", "false"), Ok(RuleValue::Bool(false)));
        assert!(!state.rules.locator_bar);
    }

    #[test]
    fn daylight_cycle_rule_forces_a_time_sync() {
        let mut state = WorldState::default();
        assert_eq!(state.set_rule("dodaylightcycle", "false"), Ok(RuleValue::Bool(false)));
        assert!(!state.daylight_cycle && state.time_sync_pending);
    }

    #[test]
    fn invalid_rule_input_is_rejected_without_changes() {
        let mut state = WorldState::default();
        assert_eq!(state.set_rule("keepinventory", "yes"), Err(RuleError::ExpectedBool));
        assert_eq!(state.set_rule("randomtickspeed", "true"), Err(RuleError::ExpectedInt));
        assert_eq!(state.set_rule("randomtickspeed", "-1"), Err(RuleError::ExpectedInt));
        assert_eq!(state.set_rule("randomtickspeed", "99999999999"), Err(RuleError::ExpectedInt));
        assert_eq!(state.set_rule("nonsense", "true"), Err(RuleError::Unknown));
        assert_eq!(state.rule("nonsense"), None);
        assert_eq!(state, WorldState::default());
    }

    #[test]
    fn difficulty_aliases_cover_names_letters_and_ids() {
        for difficulty in [Difficulty::Peaceful, Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            assert_eq!(Difficulty::from_alias(&difficulty.name().to_lowercase()), Some(difficulty));
            assert_eq!(Difficulty::from_alias(&difficulty.id().to_string()), Some(difficulty));
        }
        assert_eq!(Difficulty::from_alias("H"), Some(Difficulty::Hard));
        assert_eq!(Difficulty::from_alias("4"), None);
        assert_eq!(Difficulty::from_alias("brutal"), None);
    }

    #[test]
    fn difficulty_ids_round_trip() {
        for difficulty in [Difficulty::Peaceful, Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            assert_eq!(Difficulty::from_id(difficulty.id()), difficulty);
        }
    }
}
