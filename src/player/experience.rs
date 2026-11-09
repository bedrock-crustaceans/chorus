use crate::Tick;
use crate::entity::components::actor_id::ActorId;
use crate::level::player_data::StoredExperience;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::schedule::GameSet;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, Query, With};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub const MAX_LEVEL: i32 = 24791;

pub const LEVEL_ATTRIBUTE: &str = "minecraft:player.level";
pub const EXPERIENCE_ATTRIBUTE: &str = "minecraft:player.experience";

pub fn points_to_next_level(level: i32) -> i32 {
    match level {
        ..=15 => 2 * level + 7,
        16..=30 => 5 * level - 38,
        _ => 9 * level - 158,
    }
}

pub fn total_points_for_level(level: i32) -> i64 {
    let level = i64::from(level.clamp(0, MAX_LEVEL));
    match level {
        ..=16 => level * level + 6 * level,
        17..=31 => (5 * level * level - 81 * level + 720) / 2,
        _ => (9 * level * level - 325 * level + 4440) / 2,
    }
}

pub fn split_orb_values(mut total: i32) -> Vec<i32> {
    const SIZES: [i32; 11] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1];
    let mut values = Vec::new();
    for size in SIZES {
        while total >= size {
            values.push(size);
            total -= size;
        }
    }
    values
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Experience {
    level: i32,
    into_level: i32,
    dirty: bool,
}

impl Experience {
    pub fn restored(stored: &StoredExperience) -> Self {
        let level = stored.level.clamp(0, MAX_LEVEL);
        let (level, into_level) = if stored.level <= 0 && stored.progress == 0.0 && stored.total > 0 {
            Self::default().with_points(stored.total).parts()
        } else {
            let progress = if stored.progress.is_finite() { stored.progress.clamp(0.0, 1.0) } else { 0.0 };
            (level, ((progress * points_to_next_level(level) as f32).round() as i32).min(points_to_next_level(level) - 1))
        };
        Self { level, into_level, dirty: false }
    }

    fn with_points(mut self, amount: i32) -> Self {
        self.add_points(amount);
        self
    }

    fn parts(self) -> (i32, i32) {
        (self.level, self.into_level)
    }

    pub fn level(&self) -> i32 {
        self.level
    }

    pub fn points_in_level(&self) -> i32 {
        self.into_level
    }

    pub fn progress(&self) -> f32 {
        self.into_level as f32 / points_to_next_level(self.level) as f32
    }

    pub fn total(&self) -> i64 {
        total_points_for_level(self.level) + i64::from(self.into_level)
    }

    pub fn to_stored(&self) -> StoredExperience {
        StoredExperience {
            level: self.level,
            progress: self.progress(),
            total: self.total().min(i64::from(i32::MAX)) as i32,
        }
    }

    pub fn add_points(&mut self, amount: i32) {
        let before = *self;
        let mut into_level = i64::from(self.into_level) + i64::from(amount);
        while into_level >= i64::from(points_to_next_level(self.level)) && self.level < MAX_LEVEL {
            into_level -= i64::from(points_to_next_level(self.level));
            self.level += 1;
        }
        while into_level < 0 && self.level > 0 {
            self.level -= 1;
            into_level += i64::from(points_to_next_level(self.level));
        }
        self.into_level = if self.level >= MAX_LEVEL || into_level < 0 { 0 } else { into_level as i32 };
        self.dirty |= self.parts() != before.parts();
    }

    pub fn set_level(&mut self, level: i32) {
        let before = self.parts();
        let progress = self.progress();
        self.level = level.clamp(0, MAX_LEVEL);
        let needed = points_to_next_level(self.level);
        self.into_level = if self.level >= MAX_LEVEL { 0 } else { ((progress * needed as f32) as i32).min(needed - 1) };
        self.dirty |= self.parts() != before;
    }

    pub fn add_levels(&mut self, amount: i32) {
        self.set_level(self.level.saturating_add(amount));
    }

    pub fn remove_levels(&mut self, amount: i32) {
        self.set_level(self.level.saturating_sub(amount));
    }

    pub fn reset(&mut self) {
        *self = Self { dirty: true, ..Self::default() };
    }

    fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

pub(crate) fn experience_attributes(experience: &Experience) -> Vec<AttributeData<BedrockProtocol>> {
    let attribute = |name: &str, max: f32, value: f32| AttributeData {
        min_value: 0.0,
        max_value: max,
        current_value: value,
        default_min: 0.0,
        default_max: max,
        default_value: 0.0,
        attribute_name: name.to_string(),
        attribute_modifiers: vec![],
    };
    vec![
        attribute(LEVEL_ATTRIBUTE, MAX_LEVEL as f32, experience.level() as f32),
        attribute(EXPERIENCE_ATTRIBUTE, 1.0, experience.progress()),
    ]
}

fn experience_packet(actor: &ActorId, experience: &Experience) -> BedrockProtocol {
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: experience_attributes(experience),
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn sync_experience(mut players: Query<(&mut Experience, &mut Session, &ActorId), With<Player>>) {
    for (mut experience, mut session, actor) in &mut players {
        if session.get_state() == SessionState::Play && experience.take_dirty() {
            session.send(experience_packet(actor, &experience));
        }
    }
}

pub struct ExperiencePlugin;

impl Plugin for ExperiencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Tick, sync_experience.in_set(GameSet::Chat));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_to_next_level_follow_the_vanilla_brackets() {
        let table = [(0, 7), (1, 9), (15, 37), (16, 42), (30, 112), (31, 121), (50, 292)];
        for (level, points) in table {
            assert_eq!(points_to_next_level(level), points, "level {level}");
        }
    }

    #[test]
    fn total_points_match_the_vanilla_table() {
        let table = [(0, 0), (1, 7), (15, 315), (16, 352), (30, 1395), (31, 1507), (50, 5345)];
        for (level, total) in table {
            assert_eq!(total_points_for_level(level), total, "level {level}");
        }
    }

    #[test]
    fn totals_are_the_sum_of_the_level_costs() {
        let mut sum = 0i64;
        for level in 0..200 {
            assert_eq!(total_points_for_level(level), sum, "level {level}");
            sum += i64::from(points_to_next_level(level));
        }
    }

    #[test]
    fn adding_points_rolls_over_levels_and_keeps_progress() {
        let mut experience = Experience::default();
        experience.add_points(10);
        assert_eq!((experience.level(), experience.points_in_level()), (1, 3));
        assert!((experience.progress() - 3.0 / 9.0).abs() < 1e-6);
        experience.add_points(1507 - 10);
        assert_eq!((experience.level(), experience.points_in_level(), experience.total()), (31, 0, 1507));
        experience.add_points(60);
        assert_eq!((experience.level(), experience.points_in_level()), (31, 60));
    }

    #[test]
    fn removing_points_and_levels_clamps_at_zero() {
        let mut experience = Experience::default();
        experience.add_points(100);
        experience.add_points(-30);
        assert_eq!(experience.total(), 70);
        experience.add_points(-1000);
        assert_eq!((experience.level(), experience.total()), (0, 0));

        experience.add_points(352);
        assert_eq!(experience.level(), 16);
        experience.add_points(20);
        experience.remove_levels(4);
        assert_eq!(experience.level(), 12);
        assert!((experience.progress() - 20.0 / 42.0).abs() < 0.05);
        experience.remove_levels(100);
        assert_eq!(experience.level(), 0);
        experience.set_level(i32::MAX);
        assert_eq!((experience.level(), experience.points_in_level()), (MAX_LEVEL, 0));
    }

    #[test]
    fn only_real_changes_mark_the_component_dirty() {
        let mut experience = Experience::default();
        experience.add_points(0);
        experience.set_level(0);
        assert!(!experience.take_dirty());
        experience.add_points(1);
        assert!(experience.take_dirty());
        assert!(!experience.take_dirty());
    }

    #[test]
    fn stored_experience_round_trips_and_missing_keys_mean_zero() {
        let mut experience = Experience::default();
        experience.add_points(500);
        let restored = Experience::restored(&experience.to_stored());
        assert_eq!(
            (restored.level(), restored.points_in_level(), restored.total()),
            (experience.level(), experience.points_in_level(), 500)
        );
        assert_eq!(Experience::restored(&StoredExperience::default()), Experience::default());
        let from_total = Experience::restored(&StoredExperience {
            total: 352,
            ..StoredExperience::default()
        });
        assert_eq!(from_total.level(), 16);
        let broken = Experience::restored(&StoredExperience {
            level: -5,
            progress: f32::NAN,
            total: 0,
        });
        assert_eq!(broken, Experience::default());
    }

    #[test]
    fn orbs_split_into_the_vanilla_sizes() {
        assert_eq!(split_orb_values(100), vec![73, 17, 7, 3]);
        assert_eq!(split_orb_values(2), vec![1, 1]);
        assert_eq!(split_orb_values(5000), vec![2477, 2477, 37, 7, 1, 1]);
        assert!(split_orb_values(0).is_empty());
        for total in 0..500 {
            assert_eq!(split_orb_values(total).iter().sum::<i32>(), total);
        }
    }
}
